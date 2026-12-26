use crate::audio::DubEngine;
use crate::config::{
    atomic_write_text, is_run_at_startup, restore_settings_zip, set_run_at_startup,
    target_lang_name, AppConfig, AppProfile, CaptureMode, DubMode, EngineMode, FontScale,
    HotkeyModifier, SubtitleTheme, TargetGame, UiLang, FONT_FAMILIES, HOTKEY_KEYS, TARGET_LANGS,
    ZONE_KEYS,
};
use crate::mod_switcher::{
    create_desktop_shortcuts, inspect_status, switch_to_online, switch_to_story, GameModeStatus,
};
use crate::overlay::{OverlayManager, ZONE_SPECS};
use crate::snip::{edit_all_zones_interactive, select_screen_region, show_snip_result_popup};
use crate::tools::{
    calculate_heist, format_dollars, CooldownManager, HeistInput, SessionTracker,
    TranslationHistory, COOLDOWN_PRESETS,
};
use crate::translate::{TranslateRequest, Translator};
use crate::updater::{check_github_latest, is_newer, CURRENT_VERSION};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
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
    WM_COMMAND, WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_RBUTTONUP,
    WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_OVERLAPPED,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_APPLY_TRANSLATION: u32 = WM_APP + 2;
pub const WM_HIDE_ZONE: u32 = WM_APP + 3;
pub const WM_HIDE_ALL: u32 = WM_APP + 4;
pub const WM_SHOW_BALLOON: u32 = WM_APP + 5;
pub const WM_REQUEST_EXIT: u32 = WM_APP + 6;
pub const WM_APPLY_VISUALS: u32 = WM_APP + 7;

/// Poison-safe mutex lock helper (never panics even if another thread panicked while holding the lock).
pub fn lock_safe<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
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
const CMD_PANEL: usize = 1001;
const CMD_QUICKCHAT: usize = 1002;
const CMD_HEIST: usize = 1003;
const CMD_HISTORY: usize = 1004;
const CMD_DIAG: usize = 1005;
const CMD_WIREFRAME: usize = 1006;
const CMD_TEST: usize = 1007;
const CMD_PAUSE: usize = 1008;
const CMD_EXIT: usize = 1009;
const CMD_SNIP: usize = 1010;
const CMD_SETUP_WIZARD: usize = 1011;
const CMD_CHECK_UPDATE: usize = 1012;
const CMD_STARTUP_TOGGLE: usize = 1013;

const CMD_DUB_TOGGLE: usize = 1020;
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

const CMD_LANG_BASE: usize = 1100; // +0..TARGET_LANGS.len()
const CMD_FONT_FACE_BASE: usize = 1120; // +0..FONT_FAMILIES.len()
const CMD_HK_TOGGLE_BASE: usize = 1140; // +0..HOTKEY_KEYS.len()
const CMD_SRC_OCR_BASE: usize = 1160; // +0..installed OCR langs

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

#[inline]
fn t(lang: UiLang, tr_s: &'static str, en_s: &'static str) -> &'static str {
    match lang {
        UiLang::Tr => tr_s,
        UiLang::En => en_s,
    }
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
    pub capture_backend: Mutex<String>,
    pub exclusive_fullscreen_active: AtomicBool,
    pub exclusive_fullscreen_warned: AtomicBool,
    pub scanner_restarts: AtomicU32,
    pub translator: Translator,
    pub dub: DubEngine,
    pub history: Mutex<TranslationHistory>,
    pub cooldowns: Mutex<CooldownManager>,
    pub session: Mutex<SessionTracker>,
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

pub struct TrayController {
    pub hwnd: HWND,
    pub overlays: OverlayManager,
    pub wireframe_until: Option<std::time::Instant>,
    pub test_until: Option<std::time::Instant>,
    pub hotkeys_ok: usize,
    pub state: Arc<SharedState>,
}

static TRAY_PTR: Mutex<usize> = Mutex::new(0);

impl TrayController {
    pub fn create(state: Arc<SharedState>) -> Box<Self> {
        register_tray_class();
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("GTA5OnlineTrTrayHost"),
                w!("GTA 5 Online TR"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                HWND::default(),
                None,
                GetModuleHandleW(None).unwrap_or_default(),
                None,
            )
            .expect("tray window failed")
        };

        state.tray_hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        let cfg = lock_safe(&state.config).clone();
        let overlays = OverlayManager::new(&cfg);

        add_tray_icon(hwnd);

        let mut boxed = Box::new(Self {
            hwnd,
            overlays,
            wireframe_until: None,
            test_until: None,
            hotkeys_ok: 0,
            state,
        });
        boxed.register_hotkeys(cfg.hotkey_modifier, &cfg.disabled_hotkeys);
        *lock_safe(&TRAY_PTR) = (&mut *boxed as *mut TrayController) as usize;
        boxed
    }

    pub fn register_hotkeys(&mut self, modifier: HotkeyModifier, disabled: &[String]) -> usize {
        let bindings = [
            ("Panel", HK_PANEL, 0x4Du32),         // M
            ("Snip", HK_SNIP, 0x54u32),           // T
            ("Region", HK_REGION, 0x52u32),       // R
            ("QuickChat", HK_QUICKCHAT, 0x59u32), // Y
            ("Heist", HK_HEIST, 0x4Eu32),         // N
            ("Dub", HK_DUB, 0x44u32),             // D
            ("History", HK_HISTORY, 0x48u32),     // H
            ("Pause", HK_PAUSE, 0x50u32),         // P
            ("Exit", HK_EXIT, 0x51u32),           // Q
        ];
        let mods = modifier_bits(modifier);
        let mut ok_count = 0usize;
        unsafe {
            for (_, hk, _) in bindings {
                let _ = UnregisterHotKey(self.hwnd, hk);
            }
            for (name, hk, vk) in bindings {
                if disabled.iter().any(|d| d.eq_ignore_ascii_case(name)) {
                    continue;
                }
                if RegisterHotKey(self.hwnd, hk, mods, vk).is_ok() {
                    ok_count += 1;
                }
            }
        }
        self.hotkeys_ok = ok_count;
        ok_count
    }

    pub fn show_balloon(&self, title: &str, body: &str) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_INFO,
            ..Default::default()
        };
        write_utf16_slice(&mut nid.szInfoTitle, title);
        write_utf16_slice(&mut nid.szInfo, body);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    pub fn cleanup(&mut self) {
        if let Ok(mut p) = TRAY_PTR.lock() {
            *p = 0;
        }
        unsafe {
            for hk in [
                HK_PAUSE,
                HK_EXIT,
                HK_HISTORY,
                HK_QUICKCHAT,
                HK_DUB,
                HK_PANEL,
                HK_HEIST,
                HK_REGION,
                HK_SNIP,
            ] {
                let _ = UnregisterHotKey(self.hwnd, hk);
            }
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.state.dub.stop_playback();
        self.state.dub.stop_worker();
        self.state.translator.save_cache_now();
        self.overlays.destroy_all();
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }

    pub fn drain_ui_events(&mut self) {
        let now = std::time::Instant::now();
        if let Some(until) = self.wireframe_until {
            if now >= until {
                self.wireframe_until = None;
                self.overlays.close_wireframes();
            }
        }
        if let Some(until) = self.test_until {
            if now >= until {
                self.test_until = None;
                self.overlays.hide_all();
            }
        }

        let events = {
            let Ok(mut q) = self.state.pending_ui_events.lock() else {
                return;
            };
            std::mem::take(&mut *q)
        };
        if events.is_empty() {
            return;
        }
        let cfg = lock_safe(&self.state.config).clone();
        for ev in events {
            match ev {
                UiEvent::ShowZone {
                    key,
                    text,
                    speaker_rgb,
                } => {
                    if self.test_until.is_none() {
                        self.overlays.show_text_ex(&key, &text, &cfg, speaker_rgb);
                    }
                }
                UiEvent::HideZone { key } => {
                    if self.test_until.is_none() {
                        self.overlays.hide_zone(&key);
                    }
                }
                UiEvent::HideAll => {
                    if self.test_until.is_none() {
                        self.overlays.hide_all();
                    }
                }
                UiEvent::Balloon { title, body } => {
                    self.show_balloon(&title, &body);
                }
            }
        }
    }

    fn save_cfg(&self, cfg: &AppConfig) {
        let _ = cfg.save_atomic(&self.state.base_dir.join("altyazi_ayar.json"));
    }

    fn show_context_menu(&self) -> usize {
        let cfg = lock_safe(&self.state.config).clone();
        let lang = cfg.ui_lang;
        let hk = cfg.hotkey_modifier.prefix();
        let paused = *lock_safe(&self.state.paused);
        let backend = lock_safe(&self.state.capture_backend).clone();
        let active_zones = ZONE_KEYS
            .iter()
            .filter(|k| cfg.zones.get(**k).map(|z| z.enabled).unwrap_or(false))
            .count();

        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let status_txt = if paused {
                format!("v{CURRENT_VERSION} — {}", t(lang, "Duraklatıldı", "Paused"))
            } else {
                format!(
                    "v{CURRENT_VERSION} — {} ({active_zones} {}{} | {backend})",
                    t(lang, "Aktif", "Active"),
                    t(lang, "Bölge", "Zones"),
                    if cfg.dub_enabled { " + Dublaj" } else { "" }
                )
            };
            append_item(menu, 0, &status_txt, MF_GRAYED);
            let ocr_txt = format!(
                "OCR: {} {} | {}: {} | {}: {}",
                self.state.ocr_lang,
                if self.state.ocr_is_english {
                    "✓"
                } else {
                    "(en-US)"
                },
                t(lang, "Dil", "Lang"),
                target_lang_name(&cfg.target_lang),
                t(lang, "Önbellek", "Cache"),
                self.state.translator.cache_count()
            );
            append_item(menu, 0, &ocr_txt, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            append_item(
                menu,
                CMD_PANEL,
                &format!(
                    "{} ({hk}+M)",
                    t(lang, "Kontrol Panelini Aç", "Open Control Panel")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_SNIP,
                &format!(
                    "{} ({hk}+T)",
                    t(lang, "Anlık Menü / Ekran Çevirisi", "One-Shot Screen Snip")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_QUICKCHAT,
                &format!(
                    "{} ({hk}+Y)",
                    t(lang, "Hızlı Sohbet → EN", "Quick Chat → EN")
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HEIST,
                &format!(
                    "{} ({hk}+N)",
                    t(
                        lang,
                        "Soygun Hesaplayıcı & Sayaçlar",
                        "Heist Calculator & Cooldowns"
                    )
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_NOTES,
                t(
                    lang,
                    "Oyun İçi Not Defteri (gta_notlar.txt)",
                    "Game Notes Pad (gta_notlar.txt)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_SESSION,
                t(
                    lang,
                    "Oturum Kazanç Takipçisi ($)",
                    "Session Earnings Tracker ($)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HISTORY,
                &format!(
                    "{} ({hk}+H)",
                    t(
                        lang,
                        "Çeviri Geçmişi & Dışa Aktar",
                        "Translation History & Export"
                    )
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_GLOSSARY,
                t(
                    lang,
                    "Özel Sözlük Düzenleyici (sozluk.json)",
                    "Custom Glossary Editor (sozluk.json)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_API_SETTINGS,
                t(
                    lang,
                    "API & Motor Ayarları (DeepL / Libre / Ollama)",
                    "API & Engine Settings (DeepL / Libre / Ollama)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_DIAG,
                t(
                    lang,
                    "Tanılama, Metrikler & Kısayollar",
                    "Diagnostics, Metrics & Hotkeys",
                ),
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            // Profiles submenu
            if let Ok(sub_prof) = CreatePopupMenu() {
                append_item(
                    sub_prof,
                    CMD_PROF_STORY,
                    AppProfile::StoryMission.label(),
                    MF_STRING,
                );
                append_item(
                    sub_prof,
                    CMD_PROF_ONLINE,
                    AppProfile::OnlineFreemode.label(),
                    MF_STRING,
                );
                append_item(
                    sub_prof,
                    CMD_PROF_PRIVACY,
                    AppProfile::StreamerPrivacy.label(),
                    MF_STRING,
                );
                append_popup(
                    menu,
                    sub_prof,
                    t(lang, "Hazır Profiller (Tek Tık)", "Presets / Profiles"),
                );
            }

            // Target Game submenu (Multi-Game Support)
            if let Ok(sub_game) = CreatePopupMenu() {
                append_check(
                    sub_game,
                    CMD_GAME_GTA5,
                    &TargetGame::Gta5.label(lang),
                    matches!(cfg.target_game, TargetGame::Gta5),
                );
                append_check(
                    sub_game,
                    CMD_GAME_RDR2,
                    &TargetGame::Rdr2.label(lang),
                    matches!(cfg.target_game, TargetGame::Rdr2),
                );
                append_check(
                    sub_game,
                    CMD_GAME_ANY,
                    &TargetGame::AnyWindow.label(lang),
                    matches!(cfg.target_game, TargetGame::AnyWindow),
                );
                append_popup(
                    menu,
                    sub_game,
                    t(
                        lang,
                        "Hedef Oyun (GTA 5 / RDR2 / Evrensel)",
                        "Target Game (GTA 5 / RDR2 / Universal)",
                    ),
                );
            }

            // Dublaj submenu
            if let Ok(sub_dub) = CreatePopupMenu() {
                append_check(
                    sub_dub,
                    CMD_DUB_TOGGLE,
                    "AI Dublaj Aktif (Ctrl+Alt+D)",
                    cfg.dub_enabled,
                );
                let _ = AppendMenuW(sub_dub, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_dub,
                    CMD_DUB_LOCAL,
                    DubMode::Local.label(),
                    cfg.dub_mode == DubMode::Local,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_PIPER,
                    DubMode::Piper.label(),
                    cfg.dub_mode == DubMode::Piper,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_NEURAL,
                    DubMode::Neural.label(),
                    cfg.dub_mode == DubMode::Neural,
                );
                let _ = AppendMenuW(sub_dub, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_dub,
                    CMD_DUB_DUCK,
                    "Dublajda GTA Sesini Kıs (Audio Ducking)",
                    cfg.audio_ducking,
                );
                append_check(
                    sub_dub,
                    CMD_DUB_SKIP_OBJ,
                    "Kısa Görev Hedeflerini Seslendirme (Sadece Diyalog)",
                    cfg.dub_skip_objectives,
                );
                append_item(
                    sub_dub,
                    CMD_DUB_TEST,
                    "Test Dublajı Dinle (Lester)",
                    MF_STRING,
                );
                append_popup(menu, sub_dub, "AI Türkçe Dublaj (Sesli Okuma)");
            }

            // Zones & Picker submenu
            if let Ok(sub_zones) = CreatePopupMenu() {
                for (i, spec) in ZONE_SPECS.iter().enumerate() {
                    let en = cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false);
                    append_check(sub_zones, CMD_ZONE_BASE + i, spec.title, en);
                }
                let _ = AppendMenuW(sub_zones, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_zones,
                    CMD_EDIT_ZONES,
                    "Tüm Bölgeleri Ekranda Sürükle & Boyutlandır",
                    MF_STRING,
                );
                append_item(
                    sub_zones,
                    CMD_WIREFRAME,
                    "Tüm Bölgeleri Çerçeveli Göster (5 sn)",
                    MF_STRING,
                );
                for (i, spec) in ZONE_SPECS.iter().enumerate() {
                    let lbl = if i == 0 {
                        format!("{} Bölgesini Fareyle Seç (Ctrl+Alt+R)", spec.title)
                    } else {
                        format!("{} Bölgesini Fareyle Seç", spec.title)
                    };
                    append_item(sub_zones, CMD_PICK_ZONE_BASE + i, &lbl, MF_STRING);
                }
                let _ = AppendMenuW(sub_zones, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_zones,
                    CMD_RESET_MONITOR,
                    "Ultrawide / Aktif Monitöre Sıfırla",
                    MF_STRING,
                );
                append_popup(menu, sub_zones, "Çeviri Bölgeleri & Seçici");
            }

            // Target Language submenu
            if let Ok(sub_lang) = CreatePopupMenu() {
                for (i, (code, name)) in TARGET_LANGS.iter().enumerate() {
                    let label = format!("{name} ({code})");
                    append_check(
                        sub_lang,
                        CMD_LANG_BASE + i,
                        &label,
                        cfg.target_lang.eq_ignore_ascii_case(code),
                    );
                }
                append_popup(menu, sub_lang, "Hedef Dil (Target Language)");
            }

            // Source OCR Language submenu (Multi-language OCR!)
            let avail_ocr = crate::capture::available_ocr_languages();
            if !avail_ocr.is_empty() {
                if let Ok(sub_src) = CreatePopupMenu() {
                    for (i, tag) in avail_ocr.iter().take(24).enumerate() {
                        append_check(
                            sub_src,
                            CMD_SRC_OCR_BASE + i,
                            tag,
                            cfg.source_ocr_lang.eq_ignore_ascii_case(tag),
                        );
                    }
                    append_popup(
                        menu,
                        sub_src,
                        t(
                            lang,
                            "Kaynak OCR Dili (Oyun Dili)",
                            "Source OCR Language (Game Language)",
                        ),
                    );
                }
            }

            // Engine & Privacy submenu
            if let Ok(sub_eng) = CreatePopupMenu() {
                append_check(
                    sub_eng,
                    CMD_ENG_AUTO,
                    EngineMode::Auto.label(),
                    cfg.engine_mode == EngineMode::Auto,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_ONLINE,
                    EngineMode::OnlineOnly.label(),
                    cfg.engine_mode == EngineMode::OnlineOnly,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_OLLAMA,
                    EngineMode::OllamaFirst.label(),
                    cfg.engine_mode == EngineMode::OllamaFirst,
                );
                append_check(
                    sub_eng,
                    CMD_ENG_OLLAMA_ONLY,
                    EngineMode::OllamaOnly.label(),
                    cfg.engine_mode == EngineMode::OllamaOnly,
                );
                let _ = AppendMenuW(sub_eng, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_eng,
                    CMD_MASK_PLAYERS,
                    "Sohbet/Bildirimde Oyuncu Adlarını Maskele (Gizlilik)",
                    cfg.mask_player_names,
                );
                append_popup(menu, sub_eng, "Çeviri Motoru & Gizlilik");
            }

            // Visuals & OCR submenu
            if let Ok(sub_vis) = CreatePopupMenu() {
                append_check(
                    sub_vis,
                    CMD_CINEMATIC,
                    t(
                        lang,
                        "Sinematik Kutusuz Altyazı (Siyah Kenarlıklı)",
                        "Cinematic Borderless Subtitles (Outlined)",
                    ),
                    cfg.cinematic_subtitles,
                );
                append_check(
                    sub_vis,
                    CMD_DYNAMIC_HOLD,
                    t(
                        lang,
                        "Dinamik Okuma Süresi (Uzun Cümle Koruması)",
                        "Dynamic Read Time (Hold Longer Lines)",
                    ),
                    cfg.dynamic_read_time,
                );
                append_check(
                    sub_vis,
                    CMD_TWO_LINE_SUB,
                    t(
                        lang,
                        "2 Satırlı Altyazı Geçmişi (Önceki + Yeni)",
                        "2-Line Subtitle History (Prev + Current)",
                    ),
                    cfg.subtitle_two_line_history,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_S,
                    "Yazı Boyutu: Küçük",
                    cfg.font_scale == FontScale::Kucuk,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_M,
                    "Yazı Boyutu: Orta",
                    cfg.font_scale == FontScale::Orta,
                );
                append_check(
                    sub_vis,
                    CMD_FONT_L,
                    "Yazı Boyutu: Büyük",
                    cfg.font_scale == FontScale::Buyuk,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_CAP_AUTO,
                    CaptureMode::Auto.label(),
                    cfg.capture_mode == CaptureMode::Auto,
                );
                append_check(
                    sub_vis,
                    CMD_CAP_DXGI,
                    CaptureMode::Dxgi.label(),
                    cfg.capture_mode == CaptureMode::Dxgi,
                );
                append_check(
                    sub_vis,
                    CMD_CAP_GDI,
                    CaptureMode::Gdi.label(),
                    cfg.capture_mode == CaptureMode::Gdi,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_COVER,
                    "İngilizce Metnin Üstünü Ört",
                    cfg.cover_mode,
                );
                append_check(
                    sub_vis,
                    CMD_ALTTAB,
                    "Yalnızca GTA 5 Öndeyken Çevir (Alt+Tab)",
                    cfg.only_when_gta_focus,
                );
                append_check(
                    sub_vis,
                    CMD_AUTOEXIT,
                    "GTA 5 Kapanınca Otomatik Kapat",
                    cfg.auto_exit_with_gta,
                );
                append_check(
                    sub_vis,
                    CMD_HUDBOX,
                    "HUD Kutu Filtresi (3D Tabela Engeli)",
                    cfg.hud_box_filter,
                );
                append_check(
                    sub_vis,
                    CMD_UPSCALE,
                    "Küçük Metin 2x OCR Büyütme",
                    cfg.upscale_small_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_HIGHC,
                    "Yüksek Kontrast OCR Filtresi",
                    cfg.high_contrast_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_DUAL_PASS_OCR,
                    t(
                        lang,
                        "Çift-Geçiş Renk İzolasyonlu OCR (Parlak Sahne)",
                        "Dual-Pass Color-Isolated OCR (Bright Scenes)",
                    ),
                    cfg.dual_pass_ocr,
                );
                append_check(
                    sub_vis,
                    CMD_TRACK_WINDOW,
                    t(
                        lang,
                        "Pencereli Modda Oyun Penceresini Takip Et",
                        "Track Windowed Game Position Automatically",
                    ),
                    cfg.track_game_window,
                );
                append_check(
                    sub_vis,
                    CMD_CLIPBOARD_WATCH,
                    t(
                        lang,
                        "Pano İzleyici Modu (Ctrl+C Otomatik Çeviri)",
                        "Clipboard Watcher Mode (Auto-Translate Ctrl+C)",
                    ),
                    cfg.clipboard_translate,
                );
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                // Font family submenu
                if let Ok(sub_ff) = CreatePopupMenu() {
                    for (i, &ff) in FONT_FAMILIES.iter().enumerate() {
                        append_check(
                            sub_ff,
                            CMD_FONT_FACE_BASE + i,
                            ff,
                            cfg.font_family.eq_ignore_ascii_case(ff),
                        );
                    }
                    append_popup(
                        sub_vis,
                        sub_ff,
                        t(lang, "Altyazı Yazı Tipi (Font)", "Subtitle Font Family"),
                    );
                }
                // Subtitle color theme submenu
                if let Ok(sub_th) = CreatePopupMenu() {
                    append_check(
                        sub_th,
                        CMD_THEME_WHITE,
                        SubtitleTheme::ClassicWhite.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::ClassicWhite,
                    );
                    append_check(
                        sub_th,
                        CMD_THEME_YELLOW,
                        SubtitleTheme::GtaYellow.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::GtaYellow,
                    );
                    append_check(
                        sub_th,
                        CMD_THEME_HC,
                        SubtitleTheme::HighContrast.label(lang),
                        cfg.subtitle_theme == SubtitleTheme::HighContrast,
                    );
                    append_popup(
                        sub_vis,
                        sub_th,
                        t(lang, "Altyazı Renk Teması", "Subtitle Color Theme"),
                    );
                }
                // Hotkey modifier submenu
                if let Ok(sub_hk) = CreatePopupMenu() {
                    append_check(
                        sub_hk,
                        CMD_HK_CTRL_ALT,
                        "Ctrl + Alt + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::CtrlAlt,
                    );
                    append_check(
                        sub_hk,
                        CMD_HK_CTRL_SHIFT,
                        "Ctrl + Shift + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::CtrlShift,
                    );
                    append_check(
                        sub_hk,
                        CMD_HK_ALT_SHIFT,
                        "Alt + Shift + (M/T/R/Y/N/D/H/P/Q)",
                        cfg.hotkey_modifier == HotkeyModifier::AltShift,
                    );
                    let _ = AppendMenuW(sub_hk, MF_SEPARATOR, 0, PCWSTR::null());
                    for (idx, &(key, lbl_tr, lbl_en)) in HOTKEY_KEYS.iter().enumerate() {
                        let enabled = !cfg
                            .disabled_hotkeys
                            .iter()
                            .any(|d| d.eq_ignore_ascii_case(key));
                        append_check(
                            sub_hk,
                            CMD_HK_TOGGLE_BASE + idx,
                            t(lang, lbl_tr, lbl_en),
                            enabled,
                        );
                    }
                    append_popup(
                        sub_vis,
                        sub_hk,
                        t(lang, "Kısayol Tuş Grubu (Hotkeys)", "Hotkey Modifier Group"),
                    );
                }
                // UI Language submenu
                if let Ok(sub_uil) = CreatePopupMenu() {
                    append_check(sub_uil, CMD_UILANG_TR, "Türkçe", lang == UiLang::Tr);
                    append_check(sub_uil, CMD_UILANG_EN, "English", lang == UiLang::En);
                    append_popup(
                        sub_vis,
                        sub_uil,
                        t(
                            lang,
                            "Arayüz Dili (TR / EN)",
                            "Interface Language (TR / EN)",
                        ),
                    );
                }
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_STARTUP_TOGGLE,
                    t(
                        lang,
                        "Windows ile Otomatik Başlat",
                        "Start Automatically with Windows",
                    ),
                    is_run_at_startup(),
                );
                append_popup(
                    menu,
                    sub_vis,
                    t(lang, "Görünüm, Kısayollar & OCR", "Visuals, Hotkeys & OCR"),
                );
            }

            // Mod Switcher submenu
            if let Ok(sub_mod) = CreatePopupMenu() {
                append_item(
                    sub_mod,
                    CMD_MOD_STATUS,
                    "Oyun Klasörü Mod Durumunu Göster",
                    MF_STRING,
                );
                append_item(
                    sub_mod,
                    CMD_MOD_ONLINE,
                    "Temiz GTA Online Moduna Geç (Modları Yedekle)",
                    MF_STRING,
                );
                append_item(sub_mod, CMD_MOD_STORY, "Modlu Hikaye Moduna Geç", MF_STRING);
                let _ = AppendMenuW(sub_mod, MF_SEPARATOR, 0, PCWSTR::null());
                append_item(
                    sub_mod,
                    CMD_CREATE_SHORTCUTS,
                    t(
                        lang,
                        "Masaüstüne Online & Hikaye Kısayolları Oluştur",
                        "Create Desktop Shortcuts (Online & Story)",
                    ),
                    MF_STRING,
                );
                append_popup(menu, sub_mod, "GTA 5 Mod Geçişi (Online ↔ Hikaye)");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            append_item(
                menu,
                CMD_SETUP_WIZARD,
                "Kurulum Kontrolü / Sistem Sihirbazı",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_CHECK_UPDATE,
                "Güncellemeleri Denetle (GitHub)",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_BACKUP_ZIP,
                t(lang, "Ayarları Yedekle (.zip)", "Backup Settings (.zip)"),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_RESTORE_ZIP,
                t(
                    lang,
                    "Ayarları Yedekten Geri Yükle (.zip)",
                    "Restore Settings from Backup (.zip)",
                ),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_TEST,
                t(lang, "Test Göster (Tüm Bölgeler)", "Show Test Overlays"),
                MF_STRING,
            );
            append_item(
                menu,
                CMD_PAUSE,
                &format!(
                    "{} ({hk}+P)",
                    t(lang, "Duraklat / Devam Et", "Pause / Resume")
                ),
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            append_item(
                menu,
                CMD_EXIT,
                &format!("{} ({hk}+Q)", t(lang, "Kapat", "Exit")),
                MF_STRING,
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
            chosen.0 as usize
        }
    }

    fn handle_command(&mut self, cmd: usize) {
        match cmd {
            CMD_PANEL => open_control_panel(self.state.clone()),
            CMD_SNIP => self.run_one_shot_snip(),
            CMD_QUICKCHAT => open_quick_chat(self.state.clone()),
            CMD_HEIST => open_heist_window(self.state.clone()),
            CMD_NOTES => open_notes_window(self.state.clone()),
            CMD_SESSION => open_session_window(self.state.clone()),
            CMD_HISTORY => open_history_window(self.state.clone()),
            CMD_GLOSSARY => open_glossary_editor(self.state.clone()),
            CMD_API_SETTINGS => open_api_settings(self.state.clone()),
            CMD_EDIT_ZONES => self.run_interactive_zone_editor(),
            CMD_PROF_STORY | CMD_PROF_ONLINE | CMD_PROF_PRIVACY => {
                let prof = match cmd {
                    CMD_PROF_ONLINE => AppProfile::OnlineFreemode,
                    CMD_PROF_PRIVACY => AppProfile::StreamerPrivacy,
                    _ => AppProfile::StoryMission,
                };
                {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.apply_profile(prof);
                    if !cfg.dub_enabled {
                        self.state.dub.stop_playback();
                        self.state.dub.stop_worker();
                    }
                    self.save_cfg(&cfg);
                    self.overlays.apply_visuals(&cfg);
                }
                self.overlays.hide_all();
                self.show_balloon("Profil Uygulandı", prof.label());
            }
            CMD_DIAG => self.show_diagnostics(),
            CMD_SETUP_WIZARD => run_setup_wizard(&self.state),
            CMD_CHECK_UPDATE => self.check_updates_interactive(),
            CMD_STARTUP_TOGGLE => {
                let next = !is_run_at_startup();
                match set_run_at_startup(next) {
                    Ok(()) => self.show_balloon(
                        "Otomatik Başlatma",
                        if next {
                            "Windows açılışında otomatik başlatma AÇIK."
                        } else {
                            "Windows açılışında otomatik başlatma KAPALI."
                        },
                    ),
                    Err(e) => show_info_box("Başlangıç Ayarı Hatası", &e, true),
                }
            }
            CMD_WIREFRAME => {
                let cfg = lock_safe(&self.state.config).clone();
                self.overlays.show_wireframes(&cfg);
                self.wireframe_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
            }
            CMD_TEST => {
                let cfg = lock_safe(&self.state.config).clone();
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                for spec in ZONE_SPECS {
                    if cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false) {
                        self.overlays
                            .show_text_ex(spec.key, spec.sample_text, &cfg, None);
                    }
                }
            }
            CMD_PAUSE => self.toggle_pause(),
            CMD_EXIT => unsafe { PostQuitMessage(0) },

            CMD_DUB_TOGGLE => self.toggle_dub(),
            CMD_DUB_LOCAL | CMD_DUB_PIPER | CMD_DUB_NEURAL => {
                let mode = match cmd {
                    CMD_DUB_PIPER => DubMode::Piper,
                    CMD_DUB_NEURAL => DubMode::Neural,
                    _ => DubMode::Local,
                };
                if mode == DubMode::Local {
                    self.state.dub.stop_worker();
                }
                let mut cfg = lock_safe(&self.state.config);
                cfg.dub_mode = mode;
                self.save_cfg(&cfg);
            }
            CMD_DUB_DUCK => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.audio_ducking = !cfg.audio_ducking;
                if !cfg.audio_ducking {
                    self.state.dub.ducker.restore_gta();
                }
                self.save_cfg(&cfg);
            }
            CMD_DUB_SKIP_OBJ => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dub_skip_objectives = !cfg.dub_skip_objectives;
                self.save_cfg(&cfg);
            }
            CMD_DUB_TEST => {
                let cfg = lock_safe(&self.state.config).clone();
                let sample = "Lester: Harika iş! Şimdi kaçış aracına bin ve polislerden kurtul.";
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                self.overlays
                    .show_text_ex("Subtitle", sample, &cfg, Some(0x0080DE4A));
                let st = self.state.clone();
                std::thread::spawn(move || {
                    st.dub.speak_blocking(
                        sample,
                        "Lester: Nice work!",
                        "Subtitle",
                        cfg.dub_mode,
                        &cfg.target_lang,
                        "male",
                        &cfg.piper_model,
                        cfg.dub_volume,
                        cfg.audio_ducking,
                        false,
                        cfg.allow_custom_dub_script,
                        true,
                    );
                });
            }

            c if (CMD_ZONE_BASE..CMD_ZONE_BASE + ZONE_KEYS.len()).contains(&c) => {
                let key = ZONE_KEYS[c - CMD_ZONE_BASE];
                let mut cfg = lock_safe(&self.state.config);
                if let Some(z) = cfg.zones.get_mut(key) {
                    z.enabled = !z.enabled;
                    if !z.enabled {
                        self.overlays.hide_zone(key);
                    }
                }
                self.save_cfg(&cfg);
            }

            c if (CMD_PICK_ZONE_BASE..CMD_PICK_ZONE_BASE + ZONE_KEYS.len()).contains(&c) => {
                let idx = c - CMD_PICK_ZONE_BASE;
                let spec = ZONE_SPECS[idx];
                self.pick_zone_region(spec.key, spec.title);
            }

            CMD_RESET_MONITOR => {
                let (ml, mt, mw, mh) = crate::capture::active_gta_monitor_rect();
                let mut cfg = lock_safe(&self.state.config);
                cfg.reset_zones_for_monitor(ml, mt, mw, mh);
                self.save_cfg(&cfg);
                self.show_balloon(
                    "Bölgeler Sıfırlandı",
                    &format!("Aktif monitöre göre ayarlandı: {mw}x{mh} (x={ml}, y={mt})"),
                );
            }

            c if (CMD_LANG_BASE..CMD_LANG_BASE + TARGET_LANGS.len()).contains(&c) => {
                let (code, name) = TARGET_LANGS[c - CMD_LANG_BASE];
                let mut cfg = lock_safe(&self.state.config);
                cfg.target_lang = code.to_string();
                self.save_cfg(&cfg);
                self.show_balloon("Hedef Dil Değiştirildi", &format!("Yeni hedef dil: {name}"));
            }

            CMD_ENG_AUTO | CMD_ENG_ONLINE | CMD_ENG_OLLAMA | CMD_ENG_OLLAMA_ONLY => {
                let mode = match cmd {
                    CMD_ENG_ONLINE => EngineMode::OnlineOnly,
                    CMD_ENG_OLLAMA => EngineMode::OllamaFirst,
                    CMD_ENG_OLLAMA_ONLY => EngineMode::OllamaOnly,
                    _ => EngineMode::Auto,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.engine_mode = mode;
                self.save_cfg(&cfg);
                if mode == EngineMode::OllamaOnly {
                    self.show_balloon(
                        "Gizlilik Modu Aktif",
                        "Yalnızca yerel Ollama (127.0.0.1) kullanılacak; dış bulut isteği atılmayacak.",
                    );
                }
            }
            CMD_MASK_PLAYERS => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.mask_player_names = !cfg.mask_player_names;
                self.save_cfg(&cfg);
            }

            c if (CMD_FONT_FACE_BASE..CMD_FONT_FACE_BASE + FONT_FAMILIES.len()).contains(&c) => {
                let face = FONT_FAMILIES[c - CMD_FONT_FACE_BASE];
                let mut cfg = lock_safe(&self.state.config);
                cfg.font_family = face.to_string();
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
                self.show_balloon("Yazı Tipi Güncellendi", face);
            }
            CMD_THEME_WHITE | CMD_THEME_YELLOW | CMD_THEME_HC => {
                let th = match cmd {
                    CMD_THEME_YELLOW => SubtitleTheme::GtaYellow,
                    CMD_THEME_HC => SubtitleTheme::HighContrast,
                    _ => SubtitleTheme::ClassicWhite,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.subtitle_theme = th;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
                self.show_balloon("Altyazı Teması", th.label(cfg.ui_lang));
            }
            CMD_GAME_GTA5 | CMD_GAME_RDR2 | CMD_GAME_ANY => {
                let tg = match cmd {
                    CMD_GAME_RDR2 => TargetGame::Rdr2,
                    CMD_GAME_ANY => TargetGame::AnyWindow,
                    _ => TargetGame::Gta5,
                };
                let (lbl, ul) = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.target_game = tg.clone();
                    self.save_cfg(&cfg);
                    (tg.label(cfg.ui_lang), cfg.ui_lang)
                };
                self.show_balloon(t(ul, "Hedef Oyun Değiştirildi", "Target Game Changed"), &lbl);
            }
            c if (CMD_HK_TOGGLE_BASE..CMD_HK_TOGGLE_BASE + HOTKEY_KEYS.len()).contains(&c) => {
                let (key, _, _) = HOTKEY_KEYS[c - CMD_HK_TOGGLE_BASE];
                let (hk_mod, disabled_snap) = {
                    let mut cfg = lock_safe(&self.state.config);
                    if let Some(pos) = cfg
                        .disabled_hotkeys
                        .iter()
                        .position(|d| d.eq_ignore_ascii_case(key))
                    {
                        cfg.disabled_hotkeys.remove(pos);
                    } else {
                        cfg.disabled_hotkeys.push(key.to_string());
                    }
                    self.save_cfg(&cfg);
                    (cfg.hotkey_modifier, cfg.disabled_hotkeys.clone())
                };
                self.register_hotkeys(hk_mod, &disabled_snap);
            }
            CMD_HK_CTRL_ALT | CMD_HK_CTRL_SHIFT | CMD_HK_ALT_SHIFT => {
                let hk = match cmd {
                    CMD_HK_CTRL_SHIFT => HotkeyModifier::CtrlShift,
                    CMD_HK_ALT_SHIFT => HotkeyModifier::AltShift,
                    _ => HotkeyModifier::CtrlAlt,
                };
                let disabled_snap = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.hotkey_modifier = hk;
                    self.save_cfg(&cfg);
                    cfg.disabled_hotkeys.clone()
                };
                let ok_n = self.register_hotkeys(hk, &disabled_snap);
                let expected = 9usize.saturating_sub(disabled_snap.len());
                let msg = if ok_n == expected {
                    format!("{ok_n}/{expected} kısayol aktif: {}+(...)", hk.prefix())
                } else {
                    format!(
                        "{ok_n}/{expected} kısayol kaydedildi ({}). Bazı tuşlar başka uygulama tarafından kullanılıyor.",
                        hk.prefix()
                    )
                };
                self.show_balloon("Kısayollar Güncellendi", &msg);
            }
            CMD_UILANG_TR | CMD_UILANG_EN => {
                let ul = if cmd == CMD_UILANG_EN {
                    UiLang::En
                } else {
                    UiLang::Tr
                };
                {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.ui_lang = ul;
                    self.save_cfg(&cfg);
                }
                self.show_balloon(
                    t(ul, "Arayüz Dili", "Interface Language"),
                    t(
                        ul,
                        "Arayüz dili Türkçe olarak ayarlandı.",
                        "Interface language set to English.",
                    ),
                );
            }
            CMD_RESTORE_ZIP => {
                if let Some(zip_path) = pick_zip_file_dialog(self.hwnd) {
                    match restore_settings_zip(&self.state.base_dir, &zip_path) {
                        Ok(n) => {
                            let (ml, mt, mw, mh) = crate::capture::active_gta_monitor_rect();
                            let reloaded = AppConfig::load_or_default(
                                &self.state.base_dir.join("altyazi_ayar.json"),
                                ml,
                                mt,
                                mw,
                                mh,
                            );
                            let hk = reloaded.hotkey_modifier;
                            let dis = reloaded.disabled_hotkeys.clone();
                            {
                                let mut cfg = lock_safe(&self.state.config);
                                *cfg = reloaded.clone();
                            }
                            let _ = self.state.translator.reload_glossary();
                            self.register_hotkeys(hk, &dis);
                            self.overlays.apply_visuals(&reloaded);
                            self.show_balloon(
                                "Yedek Geri Yüklendi",
                                &format!("{n} ayar dosyası başarıyla geri yüklendi."),
                            );
                        }
                        Err(e) => show_info_box("Geri Yükleme Hatası", &e, true),
                    }
                }
            }
            CMD_FONT_S | CMD_FONT_M | CMD_FONT_L => {
                let fs = match cmd {
                    CMD_FONT_S => FontScale::Kucuk,
                    CMD_FONT_L => FontScale::Buyuk,
                    _ => FontScale::Orta,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.font_scale = fs;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
            }
            CMD_CINEMATIC => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.cinematic_subtitles = !cfg.cinematic_subtitles;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
            }
            CMD_DYNAMIC_HOLD => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dynamic_read_time = !cfg.dynamic_read_time;
                self.save_cfg(&cfg);
            }
            CMD_TWO_LINE_SUB => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.subtitle_two_line_history = !cfg.subtitle_two_line_history;
                self.save_cfg(&cfg);
            }
            CMD_CREATE_SHORTCUTS => match std::env::current_exe() {
                Ok(exe) => match create_desktop_shortcuts(&exe) {
                    Ok((on_p, st_p)) => show_info_box(
                        "Masaüstü Kısayolları Oluşturuldu ✓",
                        &format!(
                            "İki kısayol masaüstünüze eklendi:\n\n1) {}\n2) {}\n\nOnline kısayolu modları otomatik yedekleyip oyunu ve çeviriciyi birlikte açar.",
                            on_p.display(),
                            st_p.display()
                        ),
                        false,
                    ),
                    Err(e) => show_info_box("Kısayol Hatası", &e, true),
                },
                Err(e) => show_info_box("Kısayol Hatası", &e.to_string(), true),
            },
            CMD_CAP_AUTO | CMD_CAP_DXGI | CMD_CAP_GDI => {
                let cm = match cmd {
                    CMD_CAP_DXGI => CaptureMode::Dxgi,
                    CMD_CAP_GDI => CaptureMode::Gdi,
                    _ => CaptureMode::Auto,
                };
                let mut cfg = lock_safe(&self.state.config);
                cfg.capture_mode = cm;
                self.save_cfg(&cfg);
            }
            CMD_COVER => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.cover_mode = !cfg.cover_mode;
                self.save_cfg(&cfg);
            }
            CMD_ALTTAB => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.only_when_gta_focus = !cfg.only_when_gta_focus;
                self.save_cfg(&cfg);
            }
            CMD_AUTOEXIT => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.auto_exit_with_gta = !cfg.auto_exit_with_gta;
                self.save_cfg(&cfg);
            }
            CMD_HUDBOX => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.hud_box_filter = !cfg.hud_box_filter;
                self.save_cfg(&cfg);
            }
            CMD_UPSCALE => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.upscale_small_ocr = !cfg.upscale_small_ocr;
                self.save_cfg(&cfg);
            }
            c if (CMD_SRC_OCR_BASE..CMD_SRC_OCR_BASE + 24).contains(&c) => {
                let avail = crate::capture::available_ocr_languages();
                if let Some(tag) = avail.get(c - CMD_SRC_OCR_BASE) {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.source_ocr_lang = tag.clone();
                    self.save_cfg(&cfg);
                    self.show_balloon("Kaynak OCR Dili", &format!("Yeni OCR dili: {tag}"));
                }
            }
            CMD_DUAL_PASS_OCR => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.dual_pass_ocr = !cfg.dual_pass_ocr;
                self.save_cfg(&cfg);
            }
            CMD_TRACK_WINDOW => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.track_game_window = !cfg.track_game_window;
                self.save_cfg(&cfg);
            }
            CMD_CLIPBOARD_WATCH => {
                let enabled = {
                    let mut cfg = lock_safe(&self.state.config);
                    cfg.clipboard_translate = !cfg.clipboard_translate;
                    self.save_cfg(&cfg);
                    cfg.clipboard_translate
                };
                self.show_balloon(
                    "Pano İzleyici (Clipboard)",
                    if enabled {
                        "Açık: Ctrl+C ile kopyaladığınız metinler otomatik çevrilecek."
                    } else {
                        "Kapalı."
                    },
                );
            }
            CMD_HIGHC => {
                let mut cfg = lock_safe(&self.state.config);
                cfg.high_contrast_ocr = !cfg.high_contrast_ocr;
                self.save_cfg(&cfg);
            }

            CMD_MOD_STATUS => self.handle_mod_action("status"),
            CMD_MOD_ONLINE => self.handle_mod_action("online"),
            CMD_MOD_STORY => self.handle_mod_action("story"),
            CMD_BACKUP_ZIP => {
                let fname = format!(
                    "GTA5_Ceviri_Yedek_{}.zip",
                    crate::tools::local_backup_stamp()
                );
                let dst = self.state.base_dir.join(&fname);
                match crate::config::backup_settings_zip(&self.state.base_dir, &dst) {
                    Ok(n) => self.show_balloon(
                        "Yedekleme Başarılı",
                        &format!("{n} dosya yedeklendi: {fname}"),
                    ),
                    Err(e) => show_info_box("Yedekleme Hatası", &e, true),
                }
            }
            _ => {}
        }
    }

    fn run_interactive_zone_editor(&mut self) {
        self.overlays.hide_all();
        let snap = lock_safe(&self.state.config).clone();
        if let Some(updated) = edit_all_zones_interactive(&snap) {
            let mut cfg = lock_safe(&self.state.config);
            cfg.zones = updated;
            self.save_cfg(&cfg);
            self.show_balloon(
                "Bölgeler Güncellendi",
                "Tüm çeviri bölgelerinin konum ve boyutları kaydedildi.",
            );
        }
    }

    fn pick_zone_region(&mut self, key: &str, title: &str) {
        self.overlays.hide_all();
        if let Some((x, y, w, h)) = select_screen_region(&format!("{title} alanını seç")) {
            let mut cfg = lock_safe(&self.state.config);
            if let Some(z) = cfg.zones.get_mut(key) {
                z.enabled = true;
                z.x = x;
                z.y = y;
                z.width = w;
                z.height = h;
            }
            self.save_cfg(&cfg);
            self.show_balloon(
                "Bölge Kaydedildi",
                &format!("{title}: {w}x{h} (x={x}, y={y})"),
            );
        }
    }

    fn run_one_shot_snip(&mut self) {
        self.overlays.hide_all();
        let Some((x, y, w, h)) = select_screen_region("Çevrilecek menü / ekran alanını seç")
        else {
            return;
        };
        let Some(img) = crate::capture::capture_rect(x, y, w, h) else {
            show_info_box("Ekran Yakalama Hatası", "Seçilen alan yakalanamadı.", true);
            return;
        };
        let Ok(mut ocr) = crate::capture::WinRtOcr::new() else {
            show_info_box("OCR Hatası", "Windows OCR başlatılamadı.", true);
            return;
        };
        let raw = ocr.recognize(&img, true, true, false).unwrap_or_default();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            show_info_box(
                "Metin Bulunamadı",
                "Seçilen alanda okunabilir bir İngilizce metin algılanamadı.",
                false,
            );
            return;
        }
        let cfg = lock_safe(&self.state.config).clone();
        let src_iso = cfg
            .source_ocr_lang
            .split('-')
            .next()
            .unwrap_or("en")
            .to_lowercase();
        let translated = self
            .state
            .translator
            .translate_en_to_target_ex(&TranslateRequest {
                text: trimmed,
                source_lang: &src_iso,
                target_lang: &cfg.target_lang,
                zone_key: "Snip",
                mode: cfg.engine_mode,
                mask_player_names: cfg.mask_player_names,
                deepl_api_key: &cfg.deepl_api_key,
                libretranslate_url: &cfg.libretranslate_url,
                llm_api_url: &cfg.llm_api_url,
                llm_api_key: &cfg.llm_api_key,
                llm_model: &cfg.llm_model,
                llm_system_prompt: &cfg.llm_system_prompt,
            })
            .unwrap_or_else(|| "Çeviri yapılamadı (internet/Ollama kontrol edin).".into());
        show_snip_result_popup(trimmed, &translated);
    }

    fn check_updates_interactive(&self) {
        if UPDATE_CHECK_BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        let state = self.state.clone();
        std::thread::spawn(move || {
            struct BusyGuard;
            impl Drop for BusyGuard {
                fn drop(&mut self) {
                    UPDATE_CHECK_BUSY.store(false, Ordering::SeqCst);
                }
            }
            let _guard = BusyGuard;

            if let Some(info) = check_github_latest() {
                if is_newer(CURRENT_VERSION, &info.latest_tag) {
                    let title = HSTRING::from("Yeni Sürüm Bulundu!");
                    let body = HSTRING::from(format!(
                        "Mevcut sürüm: v{CURRENT_VERSION}\nYeni sürüm: {}\n\nGitHub Releases sayfasını açmak ister misiniz?",
                        info.latest_tag
                    ));
                    let res = unsafe {
                        MessageBoxW(
                            HWND::default(),
                            PCWSTR(body.as_ptr()),
                            PCWSTR(title.as_ptr()),
                            MB_YESNO | MB_ICONINFORMATION,
                        )
                    };
                    if res.0 == 6
                    /* IDYES */
                    {
                        open_url(&info.html_url);
                    }
                } else {
                    show_info_box(
                        "Güncelsiniz ✓",
                        &format!("En son sürümü kullanıyorsunuz: v{CURRENT_VERSION}"),
                        false,
                    );
                }
            } else {
                let raw = state.tray_hwnd.load(Ordering::SeqCst);
                if raw != 0 {
                    lock_safe(&state.pending_ui_events).push(UiEvent::Balloon {
                        title: "Güncelleme Kontrolü".into(),
                        body: "GitHub'a ulaşılamadı. İnternet bağlantınızı kontrol edin.".into(),
                    });
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw as *mut _),
                            WM_SHOW_BALLOON,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
        });
    }

    fn toggle_pause(&mut self) {
        let mut p = lock_safe(&self.state.paused);
        *p = !*p;
        if *p {
            self.overlays.hide_all();
            self.state.dub.stop_playback();
            self.show_balloon("GTA Online TR", "Çeviri duraklatıldı.");
        } else {
            self.show_balloon("GTA Online TR", "Çeviri devam ediyor.");
        }
    }

    fn toggle_dub(&mut self) {
        let enabled = {
            let mut cfg = lock_safe(&self.state.config);
            cfg.dub_enabled = !cfg.dub_enabled;
            if !cfg.dub_enabled {
                self.state.dub.stop_playback();
                self.state.dub.stop_worker();
            }
            self.save_cfg(&cfg);
            cfg.dub_enabled
        };
        let cfg = lock_safe(&self.state.config).clone();
        self.test_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        let msg = if enabled {
            "AI Türkçe Dublaj AÇIK (Altyazı ve Telefon)"
        } else {
            "AI Türkçe Dublaj KAPALI"
        };
        self.overlays.show_text_ex("Subtitle", msg, &cfg, None);
    }

    fn show_diagnostics(&self) {
        let cfg = lock_safe(&self.state.config).clone();
        let ms = *lock_safe(&self.state.last_ocr_ms);
        let prov = lock_safe(&self.state.translator.last_provider).clone();
        let err = lock_safe(&self.state.translator.last_error).clone();
        let dub_eng = lock_safe(&self.state.dub.last_engine).clone();
        let backend = lock_safe(&self.state.capture_backend).clone();
        let excl_fs = self
            .state
            .exclusive_fullscreen_active
            .load(Ordering::SeqCst);
        let restarts = self.state.scanner_restarts.load(Ordering::SeqCst);
        let m = self.state.translator.metrics_snapshot();
        let _ = self.state.translator.reload_glossary();
        let hk = cfg.hotkey_modifier.prefix();
        let body = format!(
            "=== KISAYOLLAR ({}/9 Aktif — {hk}+...) ===\n\
            {hk}+M : Kontrol Paneli\n\
            {hk}+R : Alt Altyazı Bölgesini Fareyle Seç\n\
            {hk}+T : Anlık Menü / Ekran Çevirisi\n\
            {hk}+Y : Hızlı Sohbet (TR → EN)\n\
            {hk}+N : Soygun Hesaplayıcı & Sayaçlar\n\
            {hk}+D : AI Dublaj Aç / Kapat\n\
            {hk}+H : Çeviri Geçmişi & Dışa Aktar\n\
            {hk}+P : Duraklat / Devam Et\n\
            {hk}+Q : Kapat\n\n\
            === SİSTEM DURUMU (Rust v{CURRENT_VERSION}) ===\n\
            Hedef Oyun : {}\n\
            Monitör : {}x{} (x={}, y={}) | Capture Exclude: {}\n\
            Yakalama Motoru : {backend} (Mod: {})\n\
            Özel Tam Ekran : {} | Watchdog Restart: {restarts}\n\
            OCR Dili : {} (Son hız: {} ms) | Hedef Dil: {}\n\
            Yazı Tipi / Tema : {} / {} | Sinematik: {} | Opaklık: %{} | HUD: {}\n\
            Çeviri Motoru : {} (Son: {})\n\
            Performans : {} istek | Önbellek İsabeti: %{} ({} deyim + {} önbellek)\n\
            Ağ Gecikmesi : Son {} ms | Ortalama {} ms ({} ağ, {} hata)\n\
            Resmi/Özel API : LLM {} | DeepL {} | LibreTranslate {}\n\
            Gizlilik : Oyuncu Maskeleme={} | Pano İzleyici={} | Python Köprü={}\n\
            Önbellek / Sözlük : {} cümle / {} terim\n\
            AI Dublaj : {} (Son ses: {})\n\
            Son Hata : {}",
            self.hotkeys_ok,
            cfg.target_game.label(cfg.ui_lang),
            cfg.screen_width,
            cfg.screen_height,
            cfg.monitor_left,
            cfg.monitor_top,
            self.overlays.can_exclude_capture,
            cfg.capture_mode.label(),
            if excl_fs {
                "UYARI (Kenarlıksız Pencere önerilir)"
            } else {
                "Hayır ✓"
            },
            self.state.ocr_lang,
            ms,
            target_lang_name(&cfg.target_lang),
            cfg.font_family,
            cfg.subtitle_theme.label(cfg.ui_lang),
            if cfg.cinematic_subtitles {
                "Açık"
            } else {
                "Kapalı"
            },
            (cfg.opacity * 100.0).round() as i32,
            if cfg.hud_box_filter {
                "Açık"
            } else {
                "Kapalı"
            },
            cfg.engine_mode.label(),
            prov,
            m.total_requests,
            m.cache_hit_pct,
            m.idiom_hits,
            m.cache_hits,
            m.last_translate_ms,
            m.avg_network_ms,
            m.network_calls,
            m.network_failures,
            if cfg.llm_api_url.trim().is_empty() || cfg.llm_model.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.deepl_api_key.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.libretranslate_url.trim().is_empty() {
                "Yok"
            } else {
                "Ayarlı ✓"
            },
            if cfg.mask_player_names {
                "Açık"
            } else {
                "Kapalı"
            },
            if cfg.clipboard_translate {
                "Açık"
            } else {
                "Kapalı"
            },
            if cfg.allow_custom_dub_script {
                "Özel Betik İzinli"
            } else {
                "SHA-256 Doğrulamalı ✓"
            },
            self.state.translator.cache_count(),
            self.state.translator.glossary_count(),
            if cfg.dub_enabled {
                cfg.dub_mode.label()
            } else {
                "Kapalı"
            },
            dub_eng,
            err
        );
        show_info_box("GTA 5 Online TR — Tanılama & Kısayollar", &body, false);
    }

    fn handle_mod_action(&self, action: &str) {
        let cfg = lock_safe(&self.state.config).clone();
        let game_dir = PathBuf::from(&cfg.gta_game_dir);
        let backup_dir = self.state.base_dir.join("Yedek_Modlar");
        let running = crate::capture::is_gta_window_open();

        match action {
            "status" => {
                let msg = match inspect_status(&game_dir, &backup_dir) {
                    GameModeStatus::CleanOnline { backed_up_count } => format!(
                        "Durum: [TEMİZ ONLINE MODU]\n\nOyun klasörü temiz (BattlEye uyumlu — tüm hikaye modları yedekte).\nYedekte bekleyen mod öğesi: {backed_up_count}\nKlasör: {}",
                        game_dir.display()
                    ),
                    GameModeStatus::ModdedStory { active_mod_items } => format!(
                        "Durum: [MODLU HİKAYE MODU]\n\nUyarı: Online'a girmeden önce Temiz Online Moduna geçin!\nAktif modlar ({}): {}",
                        active_mod_items.len(),
                        active_mod_items.join(", ")
                    ),
                    GameModeStatus::GameDirMissing => {
                        format!("GTA 5 klasörü bulunamadı:\n{}", game_dir.display())
                    }
                };
                show_info_box("GTA 5 Mod Durumu", &msg, false);
            }
            "online" => match switch_to_online(&game_dir, &backup_dir, running) {
                Ok(n) => show_info_box(
                    "Temiz Online Modu Hazır",
                    &format!("{n} mod öğesi güvenle yedeklendi.\nGTA Online'a temiz oyun klasörüyle girebilirsiniz."),
                    false,
                ),
                Err(e) => show_info_box("Online Geçiş Hatası", &e, true),
            },
            "story" => match switch_to_story(&game_dir, &backup_dir, running) {
                Ok(n) => show_info_box(
                    "Modlu Hikaye Modu Hazır",
                    &format!("{n} mod öğesi oyun klasörüne geri yüklendi.\nYalnızca Hikaye Modunda oynayın!"),
                    false,
                ),
                Err(e) => show_info_box("Hikaye Geçiş Hatası", &e, true),
            },
            _ => {}
        }
    }
}

pub fn run_setup_wizard(state: &SharedState) {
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

    let body = format!(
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
    );
    let t = HSTRING::from("GTA 5 Online TR — Kurulum Sihirbazı");
    let b = HSTRING::from(body);
    let res = unsafe {
        MessageBoxW(
            HWND::default(),
            PCWSTR(b.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_YESNO | MB_ICONINFORMATION,
        )
    };
    if res.0 == 6 {
        open_url("ms-settings:regionlanguage");
    }
}

fn add_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: load_app_icon(),
        ..Default::default()
    };
    write_utf16_slice(
        &mut nid.szTip,
        &format!("GTA 5 Online TR v{CURRENT_VERSION} — Canlı Çeviri & AI Dublaj"),
    );
    unsafe {
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn write_utf16_slice(dst: &mut [u16], src: &str) {
    let mut i = 0;
    for u in src.encode_utf16() {
        if i + 1 >= dst.len() {
            break;
        }
        dst[i] = u;
        i += 1;
    }
    if i < dst.len() {
        dst[i] = 0;
    }
}

unsafe fn append_item(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    text: &str,
    flags: windows::Win32::UI::WindowsAndMessaging::MENU_ITEM_FLAGS,
) {
    let w = HSTRING::from(text);
    let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
}

unsafe fn append_check(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    id: usize,
    text: &str,
    checked: bool,
) {
    let w = HSTRING::from(text);
    let fl = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(menu, fl, id, PCWSTR(w.as_ptr()));
}

unsafe fn append_popup(
    menu: windows::Win32::UI::WindowsAndMessaging::HMENU,
    sub: windows::Win32::UI::WindowsAndMessaging::HMENU,
    text: &str,
) {
    let w = HSTRING::from(text);
    let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
}

fn register_tray_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinst.into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrTrayHost"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = *lock_safe(&TRAY_PTR);
    if ptr != 0 {
        let ctrl = &mut *(ptr as *mut TrayController);
        match msg {
            WM_TRAY => {
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_RBUTTONUP {
                    let chosen = ctrl.show_context_menu();
                    if chosen != 0 {
                        ctrl.handle_command(chosen);
                    }
                } else if ev == WM_LBUTTONDBLCLK {
                    ctrl.handle_command(CMD_PANEL);
                }
                return LRESULT(0);
            }
            WM_COMMAND => {
                let cmd = wparam.0 & 0xFFFF;
                ctrl.handle_command(cmd);
                return LRESULT(0);
            }
            WM_HOTKEY => {
                match wparam.0 as i32 {
                    HK_PAUSE => ctrl.handle_command(CMD_PAUSE),
                    HK_EXIT => ctrl.handle_command(CMD_EXIT),
                    HK_HISTORY => ctrl.handle_command(CMD_HISTORY),
                    HK_QUICKCHAT => ctrl.handle_command(CMD_QUICKCHAT),
                    HK_DUB => ctrl.handle_command(CMD_DUB_TOGGLE),
                    HK_PANEL => ctrl.handle_command(CMD_PANEL),
                    HK_HEIST => ctrl.handle_command(CMD_HEIST),
                    HK_REGION => ctrl.handle_command(CMD_PICK_ZONE_BASE),
                    HK_SNIP => ctrl.handle_command(CMD_SNIP),
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_APPLY_TRANSLATION | WM_HIDE_ZONE | WM_HIDE_ALL | WM_SHOW_BALLOON => {
                ctrl.drain_ui_events();
                return LRESULT(0);
            }
            WM_APPLY_VISUALS => {
                let cfg = lock_safe(&ctrl.state.config).clone();
                ctrl.overlays.apply_visuals(&cfg);
                return LRESULT(0);
            }
            WM_REQUEST_EXIT => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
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

// === Quick Chat Dialog (10 Customizable Slots + Live Translate) ===
struct QuickChatCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_in: HWND,
    edit_out: HWND,
    edit_slot: HWND,
    edit_slot_lbl: HWND,
    preset_btns: Vec<HWND>,
}
static QC_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_quick_chat(state: Arc<SharedState>) {
    if let Ok(g) = QC_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const QuickChatCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(qc_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrQuickChat"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let presets = lock_safe(&state.config).quick_chat_presets.clone();
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrQuickChat"),
            w!("GTA Online Hızlı Sohbet (10 Özelleştirilebilir Şablon + → EN)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            170,
            560,
            425,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let edit_in = create_edit_box(hwnd, hinst, "", 16, 16, 396, 28);
        create_button(hwnd, hinst, 2001, "Çevir & Kopyala", 422, 16, 110, 28);

        let edit_out = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!("Mesaj yazıp 'Çevir & Kopyala'ya tıklayın ya da aşağıdaki 10 şablondan birine basın."),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            54,
            516,
            54,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_out);

        let mut preset_btns = Vec::new();
        for idx in 0..10usize {
            let label = presets
                .get(idx)
                .map(|(l, _)| l.as_str())
                .unwrap_or("Boş Slot");
            let col = (idx % 2) as i32;
            let row = (idx / 2) as i32;
            let x = 16 + col * 264;
            let y = 120 + row * 36;
            let wl = HSTRING::from(format!("{}. {label}", idx + 1));
            let b = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                x,
                y,
                252,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU((2010 + idx) as *mut _),
                hinst,
                None,
            )
            .unwrap_or_default();
            apply_dialog_font(b);
            preset_btns.push(b);
        }

        create_label(
            hwnd,
            hinst,
            "Şablon Güncelle — Slot (1-10):",
            16,
            312,
            195,
            20,
        );
        let edit_slot = create_edit_box(hwnd, hinst, "1", 214, 310, 40, 24);
        create_label(hwnd, hinst, "Başlık:", 264, 312, 50, 20);
        let edit_slot_lbl = create_edit_box(hwnd, hinst, "Yeni Şablon", 316, 310, 216, 24);
        create_button(
            hwnd,
            hinst,
            2002,
            "Üstteki Mesajı Slota Kaydet",
            16,
            344,
            250,
            30,
        );
        create_button(hwnd, hinst, 2003, "Kapat", 432, 344, 100, 30);

        let ctx = Box::new(QuickChatCtx {
            hwnd,
            state,
            edit_in,
            edit_out,
            edit_slot,
            edit_slot_lbl,
            preset_btns,
        });
        if let Ok(mut g) = QC_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn qc_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = QC_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const QuickChatCtx);
                if (2010..2020).contains(&id) {
                    let idx = id - 2010;
                    let presets = lock_safe(&ctx.state.config).quick_chat_presets.clone();
                    if let Some((_, en)) = presets.get(idx) {
                        set_clipboard_text(en);
                        let w = HSTRING::from(format!("Panoya kopyalandı: {en}"));
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    }
                } else if id == 2002 {
                    let slot_idx = read_edit_text(ctx.edit_slot)
                        .trim()
                        .parse::<usize>()
                        .unwrap_or(1)
                        .clamp(1, 10)
                        - 1;
                    let lbl = read_edit_text(ctx.edit_slot_lbl).trim().to_string();
                    let msg_txt = read_edit_text(ctx.edit_in).trim().to_string();
                    if !lbl.is_empty() && !msg_txt.is_empty() {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            while cfg.quick_chat_presets.len() <= slot_idx {
                                cfg.quick_chat_presets
                                    .push(("Boş Slot".into(), String::new()));
                            }
                            cfg.quick_chat_presets[slot_idx] = (lbl.clone(), msg_txt);
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        if let Some(&b) = ctx.preset_btns.get(slot_idx) {
                            let wl = HSTRING::from(format!("{}. {lbl}", slot_idx + 1));
                            let _ = SetWindowTextW(b, PCWSTR(wl.as_ptr()));
                        }
                        let w = HSTRING::from(format!("Slot {} güncellendi ✓", slot_idx + 1));
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    } else {
                        let w = HSTRING::from(
                            "Önce üstteki kutuya İngilizce mesajı ve aşağıya başlığı yazın.",
                        );
                        let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                    }
                } else if id == 2003 {
                    let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                } else if id == 2001 {
                    let txt = read_edit_text(ctx.edit_in);
                    let cfg = lock_safe(&ctx.state.config).clone();
                    if !txt.trim().is_empty() {
                        if let Some(en) = ctx.state.translator.translate_chat_to_en_ex(
                            &txt,
                            &cfg.target_lang,
                            cfg.engine_mode,
                            &cfg.deepl_api_key,
                            &cfg.libretranslate_url,
                        ) {
                            set_clipboard_text(&en);
                            let w = HSTRING::from(format!("Panoya kopyalandı:\r\n{en}"));
                            let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                        } else {
                            let w = HSTRING::from(
                                "Çeviri yapılamadı (internet/Ollama bağlantısını kontrol edin).",
                            );
                            let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                        }
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = QC_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut QuickChatCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Control Panel Window (Ctrl+Alt+M) ===
struct ControlPanelCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    chk_zones: Vec<(String, HWND)>,
    chk_cover: HWND,
    chk_cinematic: HWND,
    chk_alttab: HWND,
    chk_hudbox: HWND,
    chk_dub: HWND,
    chk_duck: HWND,
    chk_skip_obj: HWND,
    chk_startup: HWND,
    chk_mask_players: HWND,
}
static CP_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_control_panel(state: Arc<SharedState>) {
    if let Ok(g) = CP_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const ControlPanelCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(cp_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrPanel"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = lock_safe(&state.config).clone();
    let lang = cfg.ui_lang;
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let title_str = format!(
            "GTA 5 Online TR — {} (v{CURRENT_VERSION})",
            t(lang, "Kontrol Paneli", "Control Panel")
        );
        let title_w = HSTRING::from(title_str);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrPanel"),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            150,
            540,
            545,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let mut chk_zones = Vec::new();
        let mut y = 16;
        for (i, spec) in ZONE_SPECS.iter().enumerate() {
            let en = cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false);
            let h = create_checkbox(hwnd, hinst, 3000 + i, spec.title, 18, y, 250, en);
            chk_zones.push((spec.key.to_string(), h));
            y += 28;
        }

        let chk_cover = create_checkbox(
            hwnd,
            hinst,
            3010,
            "İngilizce Metnin Üstünü Ört",
            18,
            170,
            255,
            cfg.cover_mode,
        );
        let chk_cinematic = create_checkbox(
            hwnd,
            hinst,
            3013,
            "Sinematik Kutusuz Altyazı (Kenarlıklı)",
            18,
            198,
            275,
            cfg.cinematic_subtitles,
        );
        let chk_alttab = create_checkbox(
            hwnd,
            hinst,
            3011,
            "Yalnızca GTA 5 Öndeyken Çevir",
            18,
            226,
            265,
            cfg.only_when_gta_focus,
        );
        let chk_hudbox = create_checkbox(
            hwnd,
            hinst,
            3012,
            "HUD Kutu Filtresi (3D Tabela Engeli)",
            18,
            254,
            270,
            cfg.hud_box_filter,
        );
        let chk_dub = create_checkbox(
            hwnd,
            hinst,
            3020,
            "AI Türkçe Dublaj Aktif (Ctrl+Alt+D)",
            18,
            290,
            280,
            cfg.dub_enabled,
        );
        let chk_duck = create_checkbox(
            hwnd,
            hinst,
            3021,
            "Dublajda GTA Sesini Kıs (Ducking)",
            18,
            318,
            280,
            cfg.audio_ducking,
        );
        let chk_skip_obj = create_checkbox(
            hwnd,
            hinst,
            3022,
            "Kısa Görev Hedeflerini Seslendirme",
            18,
            346,
            280,
            cfg.dub_skip_objectives,
        );
        let chk_startup = create_checkbox(
            hwnd,
            hinst,
            3023,
            "Windows ile Otomatik Başlat",
            18,
            374,
            280,
            is_run_at_startup(),
        );
        let chk_mask_players = create_checkbox(
            hwnd,
            hinst,
            3024,
            "Oyuncu Adlarını Maskele (Gizlilik)",
            18,
            402,
            280,
            cfg.mask_player_names,
        );

        let buttons = [
            (
                3106usize,
                t(lang, "Anlık Ekran Çevir (Snip)", "One-Shot Screen Snip"),
                306,
                16,
            ),
            (
                3109usize,
                t(
                    lang,
                    "Bölgeleri Sürükle / Boyutlandır",
                    "Move & Resize All Zones",
                ),
                306,
                52,
            ),
            (
                3110usize,
                t(lang, "API & Motor Ayarları", "API & Engine Settings"),
                306,
                88,
            ),
            (
                3111usize,
                t(lang, "Özel Sözlük Düzenleyici", "Custom Glossary Editor"),
                306,
                124,
            ),
            (
                3112usize,
                t(lang, "Oyun İçi Not Defteri", "Game Notes Pad"),
                306,
                160,
            ),
            (
                3101usize,
                t(lang, "Hızlı Sohbet (→ EN)", "Quick Chat (→ EN)"),
                306,
                196,
            ),
            (
                3102usize,
                t(lang, "Soygun & Sayaçlar", "Heist & Cooldowns"),
                306,
                232,
            ),
            (
                3103usize,
                t(lang, "Temiz Online Moduna Geç", "Switch to Clean Online"),
                306,
                268,
            ),
            (
                3104usize,
                t(lang, "Modlu Hikaye Moduna Geç", "Switch to Modded Story"),
                306,
                304,
            ),
            (
                3107usize,
                t(lang, "Kurulum / Sistem Kontrolü", "Setup / System Check"),
                306,
                340,
            ),
            (
                3108usize,
                t(lang, "Güncellemeleri Denetle", "Check for Updates"),
                306,
                376,
            ),
            (
                3105usize,
                t(lang, "Kaydet & Kapat", "Save & Close"),
                306,
                456,
            ),
        ];
        for (id, label, bx, by) in buttons {
            let wl = HSTRING::from(label);
            if let Ok(b) = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                bx,
                by,
                204,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _),
                hinst,
                None,
            ) {
                apply_dialog_font(b);
            }
        }

        let ctx = Box::new(ControlPanelCtx {
            hwnd,
            state,
            chk_zones,
            chk_cover,
            chk_cinematic,
            chk_alttab,
            chk_hudbox,
            chk_dub,
            chk_duck,
            chk_skip_obj,
            chk_startup,
            chk_mask_players,
        });
        if let Ok(mut g) = CP_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn create_checkbox(
    parent: HWND,
    hinst: windows::Win32::Foundation::HMODULE,
    id: usize,
    label: &str,
    x: i32,
    y: i32,
    w: i32,
    checked: bool,
) -> HWND {
    let wl = HSTRING::from(label);
    let h = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        PCWSTR(wl.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
        x,
        y,
        w,
        24,
        parent,
        windows::Win32::UI::WindowsAndMessaging::HMENU(id as *mut _),
        hinst,
        None,
    )
    .unwrap_or_default();
    SendMessageW(h, BM_SETCHECK, WPARAM(usize::from(checked)), LPARAM(0));
    apply_dialog_font(h);
    h
}

unsafe fn is_checked(hwnd: HWND) -> bool {
    SendMessageW(hwnd, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 != 0
}

unsafe extern "system" fn cp_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = CP_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const ControlPanelCtx);
                if id == 3101 {
                    open_quick_chat(ctx.state.clone());
                } else if id == 3102 {
                    open_heist_window(ctx.state.clone());
                } else if id == 3106 {
                    // Post asynchronously so we NEVER hold TRAY_PTR lock across the modal snip loop!
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_SNIP),
                            LPARAM(0),
                        );
                    }
                } else if id == 3107 {
                    run_setup_wizard(&ctx.state);
                } else if id == 3108 {
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_CHECK_UPDATE),
                            LPARAM(0),
                        );
                    }
                } else if id == 3109 {
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_COMMAND,
                            WPARAM(CMD_EDIT_ZONES),
                            LPARAM(0),
                        );
                    }
                } else if id == 3110 {
                    open_api_settings(ctx.state.clone());
                } else if id == 3111 {
                    open_glossary_editor(ctx.state.clone());
                } else if id == 3112 {
                    open_notes_window(ctx.state.clone());
                } else if id == 3103 || id == 3104 {
                    let cfg = lock_safe(&ctx.state.config).clone();
                    let gdir = PathBuf::from(&cfg.gta_game_dir);
                    let bdir = ctx.state.base_dir.join("Yedek_Modlar");
                    let running = crate::capture::is_gta_window_open();
                    if id == 3103 {
                        match switch_to_online(&gdir, &bdir, running) {
                            Ok(n) => show_info_box(
                                "Online Modu",
                                &format!("{n} mod yedeklendi. Online'a güvenle girebilirsiniz."),
                                false,
                            ),
                            Err(e) => show_info_box("Hata", &e, true),
                        }
                    } else {
                        match switch_to_story(&gdir, &bdir, running) {
                            Ok(n) => show_info_box(
                                "Hikaye Modu",
                                &format!("{n} mod geri yüklendi."),
                                false,
                            ),
                            Err(e) => show_info_box("Hata", &e, true),
                        }
                    }
                } else if id == 3105 || (3000..=3025).contains(&id) {
                    {
                        let mut cfg = lock_safe(&ctx.state.config);
                        for (key, h) in &ctx.chk_zones {
                            if let Some(z) = cfg.zones.get_mut(key) {
                                z.enabled = is_checked(*h);
                            }
                        }
                        cfg.cover_mode = is_checked(ctx.chk_cover);
                        cfg.cinematic_subtitles = is_checked(ctx.chk_cinematic);
                        cfg.only_when_gta_focus = is_checked(ctx.chk_alttab);
                        cfg.hud_box_filter = is_checked(ctx.chk_hudbox);
                        cfg.dub_enabled = is_checked(ctx.chk_dub);
                        cfg.audio_ducking = is_checked(ctx.chk_duck);
                        cfg.dub_skip_objectives = is_checked(ctx.chk_skip_obj);
                        cfg.mask_player_names = is_checked(ctx.chk_mask_players);
                        if id == 3023 {
                            let _ = set_run_at_startup(is_checked(ctx.chk_startup));
                        }
                        if !cfg.dub_enabled {
                            ctx.state.dub.stop_playback();
                            ctx.state.dub.stop_worker();
                        }
                        let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                    }
                    let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                    if th != 0 {
                        let _ = PostMessageW(
                            HWND(th as *mut _),
                            WM_APPLY_VISUALS,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                    if id == 3105 {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = CP_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut ControlPanelCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Custom Heist Cut Calculator & All 6 Cooldown Timers Window ===
struct HeistCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_base: HWND,
    edit_sec: HWND,
    edit_fee: HWND,
    chk_hard: HWND,
    edit_cuts: [HWND; 4],
    out_box: HWND,
}
static HEIST_CTX: Mutex<usize> = Mutex::new(0);

#[allow(clippy::too_many_arguments)]
unsafe fn create_edit_box(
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

pub fn open_heist_window(state: Arc<SharedState>) {
    if let Ok(g) = HEIST_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const HeistCtx);
                render_heist_from_inputs(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(heist_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrHeist"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrHeist"),
            w!("GTA Online — Soygun Payı Hesaplayıcı & 6 Cooldown Sayacı"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            300,
            130,
            600,
            560,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        create_label(hwnd, hinst, "Ana Ganimet ($):", 16, 12, 130, 18);
        create_label(hwnd, hinst, "İkincil ($):", 162, 12, 120, 18);
        create_label(hwnd, hinst, "Kesinti (%):", 298, 12, 90, 18);
        let edit_base = create_edit_box(hwnd, hinst, "1300000", 16, 32, 136, 24);
        let edit_sec = create_edit_box(hwnd, hinst, "450000", 162, 32, 126, 24);
        let edit_fee = create_edit_box(hwnd, hinst, "12", 298, 32, 72, 24);
        let chk_hard = create_checkbox(hwnd, hinst, 4011, "Hard Mode (+%10)", 384, 32, 185, false);

        create_label(hwnd, hinst, "Host (%):", 16, 64, 72, 18);
        create_label(hwnd, hinst, "Oyuncu 2:", 100, 64, 72, 18);
        create_label(hwnd, hinst, "Oyuncu 3:", 184, 64, 72, 18);
        create_label(hwnd, hinst, "Oyuncu 4:", 268, 64, 72, 18);
        let c0 = create_edit_box(hwnd, hinst, "85", 16, 84, 72, 24);
        let c1 = create_edit_box(hwnd, hinst, "15", 100, 84, 72, 24);
        let c2 = create_edit_box(hwnd, hinst, "0", 184, 84, 72, 24);
        let c3 = create_edit_box(hwnd, hinst, "0", 268, 84, 72, 24);
        create_button(hwnd, hinst, 4010, "Hesapla", 356, 82, 100, 28);
        create_button(hwnd, hinst, 4001, "Cayo 85/15", 466, 82, 102, 28);

        let out_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            118,
            552,
            235,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        let timer_btns = [
            (4003usize, "Cayo Solo (144dk)"),
            (4007usize, "Cayo Ekip (48dk)"),
            (4004usize, "Gece Kulübü (48dk)"),
            (4005usize, "Bunker (140dk)"),
            (4008usize, "Asit Lab (180dk)"),
            (4009usize, "Şans Çarkı (24s)"),
            (4002usize, "Casino Elmas (50/50)"),
            (4012usize, "Sayaçları Sıfırla"),
            (4006usize, "Durumu Yenile"),
        ];
        for (i, (id, lbl)) in timer_btns.iter().enumerate() {
            let x = 16 + ((i % 3) as i32) * 188;
            let y = 366 + ((i / 3) as i32) * 38;
            create_button(hwnd, hinst, *id, lbl, x, y, 176, 30);
        }

        let ctx = Box::new(HeistCtx {
            hwnd,
            state,
            edit_base,
            edit_sec,
            edit_fee,
            chk_hard,
            edit_cuts: [c0, c1, c2, c3],
            out_box,
        });
        render_heist_from_inputs(&ctx);
        if let Ok(mut g) = HEIST_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe fn set_heist_preset(
    ctx: &HeistCtx,
    base: &str,
    sec: &str,
    fee: &str,
    hard: bool,
    cuts: [&str; 4],
) {
    let wb = HSTRING::from(base);
    let ws = HSTRING::from(sec);
    let wf = HSTRING::from(fee);
    let _ = SetWindowTextW(ctx.edit_base, PCWSTR(wb.as_ptr()));
    let _ = SetWindowTextW(ctx.edit_sec, PCWSTR(ws.as_ptr()));
    let _ = SetWindowTextW(ctx.edit_fee, PCWSTR(wf.as_ptr()));
    SendMessageW(
        ctx.chk_hard,
        BM_SETCHECK,
        WPARAM(usize::from(hard)),
        LPARAM(0),
    );
    for (i, c) in cuts.iter().enumerate() {
        let wc = HSTRING::from(*c);
        let _ = SetWindowTextW(ctx.edit_cuts[i], PCWSTR(wc.as_ptr()));
    }
}

unsafe fn render_heist_from_inputs(ctx: &HeistCtx) {
    let parse_f = |h: HWND, def: f64| -> f64 {
        read_edit_text(h)
            .replace(['.', ',', '$', ' '], "")
            .parse::<f64>()
            .unwrap_or(def)
    };
    let parse_u = |h: HWND| -> u32 {
        read_edit_text(h)
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
            .min(100)
    };
    let base = parse_f(ctx.edit_base, 1_300_000.0);
    let sec = parse_f(ctx.edit_sec, 0.0);
    let fee = read_edit_text(ctx.edit_fee)
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .unwrap_or(12.0);
    let hard = is_checked(ctx.chk_hard);
    let cuts = [
        parse_u(ctx.edit_cuts[0]),
        parse_u(ctx.edit_cuts[1]),
        parse_u(ctx.edit_cuts[2]),
        parse_u(ctx.edit_cuts[3]),
    ];
    let r = calculate_heist(&HeistInput {
        base_loot: base,
        secondary_loot: sec,
        hard_mode: hard,
        fee_percent: fee,
        cuts,
    });
    let mut s = format!(
        "=== SOYGUN PAYI HESAPLAYICI {} ===\r\n\
         Brüt Ganimet : {}  |  Kesinti (%{fee}): -{}\r\n\
         Net Dağıtım  : {}  |  Toplam Pay: %{}{}\r\n\
         Host (%{}) : {}   |   Oyuncu 2 (%{}) : {}\r\n\
         Oyuncu 3 (%{}) : {}   |   Oyuncu 4 (%{}) : {}\r\n\r\n\
         === AKTİF COOLDOWN SAYAÇLARI (6 Adet) ===\r\n",
        if hard { "[HARD +%10]" } else { "[NORMAL]" },
        format_dollars(r.gross),
        format_dollars(r.fee_amount),
        format_dollars(r.net),
        r.total_cut_pct,
        if r.total_cut_pct != 100 {
            "  (UYARI: %100 değil!)"
        } else {
            ""
        },
        cuts[0],
        format_dollars(r.player_payouts[0]),
        cuts[1],
        format_dollars(r.player_payouts[1]),
        cuts[2],
        format_dollars(r.player_payouts[2]),
        cuts[3],
        format_dollars(r.player_payouts[3]),
    );
    if let Ok(cd) = ctx.state.cooldowns.lock() {
        for p in COOLDOWN_PRESETS {
            s.push_str(&format!("{:<38} : {}\r\n", p.name, cd.remaining_str(p.key)));
        }
    }
    let w = HSTRING::from(s);
    let _ = SetWindowTextW(ctx.out_box, PCWSTR(w.as_ptr()));
}

unsafe extern "system" fn heist_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = HEIST_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const HeistCtx);
                let tpath = ctx.state.base_dir.join("sayaclar.json");
                match id {
                    4001 => {
                        set_heist_preset(
                            ctx,
                            "1300000",
                            "450000",
                            "12",
                            false,
                            ["85", "15", "0", "0"],
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4002 => {
                        set_heist_preset(ctx, "3290000", "0", "25", false, ["50", "50", "0", "0"]);
                        render_heist_from_inputs(ctx);
                    }
                    4003 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "CayoSolo",
                            "Cayo Perico (Solo Bekleme)",
                            144,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4007 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "CayoTeam",
                            "Cayo Perico (Ekip Bekleme)",
                            48,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4004 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Nightclub",
                            "Gece Kulübü Kasası",
                            48,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4005 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Bunker",
                            "Bunker Üretim / İkmal",
                            140,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4008 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "AcidLab",
                            "Asit Laboratuvarı",
                            180,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4009 => {
                        lock_safe(&ctx.state.cooldowns).start(
                            "Wheel",
                            "Casino Şans Çarkı",
                            1440,
                            &tpath,
                        );
                        render_heist_from_inputs(ctx);
                    }
                    4012 => {
                        lock_safe(&ctx.state.cooldowns).clear_all(&tpath);
                        render_heist_from_inputs(ctx);
                    }
                    4006 | 4010 | 4011 => render_heist_from_inputs(ctx),
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = HEIST_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut HeistCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn read_edit_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 1024];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

#[allow(clippy::too_many_arguments)]
unsafe fn create_label(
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
unsafe fn create_button(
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

// === API & Engine Settings Window (LLM OpenAI/Groq/Gemini + DeepL + LibreTranslate + Ollama) ===
struct ApiSettingsCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_llm_url: HWND,
    edit_llm_key: HWND,
    edit_llm_model: HWND,
    edit_deepl: HWND,
    edit_libre: HWND,
    edit_ollama: HWND,
    edit_opacity: HWND,
    status_box: HWND,
}
static API_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_api_settings(state: Arc<SharedState>) {
    if let Ok(g) = API_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const ApiSettingsCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(api_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrApiSettings"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = lock_safe(&state.config).clone();
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrApiSettings"),
            w!("API & Çeviri Motoru Ayarları (LLM / DeepL / LibreTranslate / Ollama)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            310,
            110,
            580,
            575,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        create_label(
            hwnd,
            hinst,
            "Evrensel LLM URL (Groq / Gemini / OpenRouter / DeepSeek / LM Studio):",
            16,
            12,
            535,
            20,
        );
        let edit_llm_url = create_edit_box(hwnd, hinst, &cfg.llm_api_url, 16, 34, 534, 26);

        let llm_k_lbl = if cfg.llm_api_key.trim().is_empty() {
            "LLM API Anahtarı (LM Studio için boş bırakılabilir):"
        } else {
            "LLM API Anahtarı (Ayarlı ✓ — değiştirmek için yeni anahtar girin):"
        };
        create_label(hwnd, hinst, llm_k_lbl, 16, 68, 430, 20);
        let edit_llm_key = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_AUTOHSCROLL | ES_PASSWORD) as u32,
                ),
            16,
            90,
            425,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_llm_key);
        create_button(hwnd, hinst, 6006, "LLM Sil", 450, 89, 100, 28);

        create_label(
            hwnd,
            hinst,
            "LLM Model Adı (örn. llama-3.3-70b-versatile / gemini-2.5-flash):",
            16,
            124,
            535,
            20,
        );
        let edit_llm_model = create_edit_box(hwnd, hinst, &cfg.llm_model, 16, 146, 534, 26);

        let deepl_lbl = if cfg.deepl_api_key.trim().is_empty() {
            "DeepL API Anahtarı (boş = kapalı, :fx ücretsiz destekli):"
        } else {
            "DeepL API Anahtarı (Ayarlı ✓ — değiştirmek için yeni anahtar girin):"
        };
        create_label(hwnd, hinst, deepl_lbl, 16, 182, 430, 20);
        let edit_deepl = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_AUTOHSCROLL | ES_PASSWORD) as u32,
                ),
            16,
            204,
            425,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_deepl);
        create_button(hwnd, hinst, 6002, "DeepL Sil", 450, 203, 100, 28);

        create_label(
            hwnd,
            hinst,
            "LibreTranslate Sunucu URL (örn. http://127.0.0.1:5000):",
            16,
            238,
            535,
            20,
        );
        let edit_libre = create_edit_box(hwnd, hinst, &cfg.libretranslate_url, 16, 260, 534, 26);

        create_label(
            hwnd,
            hinst,
            "Ollama Yerel Model Adı (Gizlilik Modu / Yedek CPU):",
            16,
            294,
            420,
            20,
        );
        let edit_ollama = create_edit_box(hwnd, hinst, &cfg.ollama_model, 16, 316, 425, 26);
        create_button(hwnd, hinst, 6003, "Ollama Tara", 450, 315, 100, 28);

        create_label(
            hwnd,
            hinst,
            "Altyazı Kutu Opaklığı (50 - 100 %):",
            16,
            352,
            260,
            20,
        );
        let edit_opacity = create_edit_box(
            hwnd,
            hinst,
            &format!("{}", (cfg.opacity * 100.0).round() as i32),
            280,
            350,
            80,
            26,
        );

        let status_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!("Not: API anahtarlarınız asla loglara veya ZIP yedeklerine yazılmaz."),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            390,
            534,
            80,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(status_box);

        create_button(hwnd, hinst, 6001, "Ayarları Kaydet", 16, 484, 165, 32);
        create_button(hwnd, hinst, 6004, "Motoru Test Et", 196, 484, 165, 32);
        create_button(hwnd, hinst, 6005, "Kapat", 440, 484, 110, 32);

        let ctx = Box::new(ApiSettingsCtx {
            hwnd,
            state,
            edit_llm_url,
            edit_llm_key,
            edit_llm_model,
            edit_deepl,
            edit_libre,
            edit_ollama,
            edit_opacity,
            status_box,
        });
        if let Ok(mut g) = API_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn api_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = API_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const ApiSettingsCtx);
                match id {
                    6001 => {
                        let new_llm_url = read_edit_text(ctx.edit_llm_url).trim().to_string();
                        let new_llm_key = read_edit_text(ctx.edit_llm_key).trim().to_string();
                        let new_llm_model = read_edit_text(ctx.edit_llm_model).trim().to_string();
                        let new_deepl = read_edit_text(ctx.edit_deepl).trim().to_string();
                        let new_libre = read_edit_text(ctx.edit_libre).trim().to_string();
                        let new_oll = read_edit_text(ctx.edit_ollama).trim().to_string();
                        let op_raw = read_edit_text(ctx.edit_opacity).trim().to_string();
                        let parsed_op = op_raw
                            .parse::<f64>()
                            .ok()
                            .map(|v| (v.clamp(50.0, 100.0)) / 100.0);

                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.llm_api_url = new_llm_url;
                            if !new_llm_key.is_empty() {
                                cfg.llm_api_key = new_llm_key;
                            }
                            cfg.llm_model = new_llm_model;
                            if !new_deepl.is_empty() {
                                cfg.deepl_api_key = new_deepl;
                            }
                            cfg.libretranslate_url = new_libre;
                            if !new_oll.is_empty() {
                                cfg.ollama_model = new_oll.clone();
                                *lock_safe(&ctx.state.translator.ollama_model) = new_oll;
                            }
                            if let Some(op) = parsed_op {
                                cfg.opacity = op;
                            }
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_llm_key, w!(""));
                        let _ = SetWindowTextW(ctx.edit_deepl, w!(""));
                        let th = ctx.state.tray_hwnd.load(Ordering::SeqCst);
                        if th != 0 {
                            let _ = PostMessageW(
                                HWND(th as *mut _),
                                WM_APPLY_VISUALS,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        let wmsg = HSTRING::from("✓ Ayarlar kaydedildi ve uygulandı.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6006 => {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.llm_api_key.clear();
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_llm_key, w!(""));
                        let wmsg = HSTRING::from("LLM API anahtarı temizlendi.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6002 => {
                        {
                            let mut cfg = lock_safe(&ctx.state.config);
                            cfg.deepl_api_key.clear();
                            let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
                        }
                        let _ = SetWindowTextW(ctx.edit_deepl, w!(""));
                        let wmsg = HSTRING::from("DeepL API anahtarı temizlendi.");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                    }
                    6003 => {
                        if let Some(model) = ctx.state.translator.probe_ollama() {
                            let wm = HSTRING::from(model.as_str());
                            let _ = SetWindowTextW(ctx.edit_ollama, PCWSTR(wm.as_ptr()));
                            let wmsg =
                                HSTRING::from(format!("Ollama bulundu ✓ Aktif model: {model}"));
                            let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                        } else {
                            let wmsg = HSTRING::from(
                                "Ollama (127.0.0.1:11434) yanıt vermedi. Ollama'nın açık olduğundan emin olun.",
                            );
                            let _ = SetWindowTextW(ctx.status_box, PCWSTR(wmsg.as_ptr()));
                        }
                    }
                    6004 => {
                        if API_TEST_BUSY.swap(true, Ordering::SeqCst) {
                            return LRESULT(0);
                        }
                        let wbusy = HSTRING::from("Çeviri motoru test ediliyor...");
                        let _ = SetWindowTextW(ctx.status_box, PCWSTR(wbusy.as_ptr()));
                        let st = ctx.state.clone();
                        let status_raw = ctx.status_box.0 as isize;
                        std::thread::spawn(move || {
                            struct TestGuard;
                            impl Drop for TestGuard {
                                fn drop(&mut self) {
                                    API_TEST_BUSY.store(false, Ordering::SeqCst);
                                }
                            }
                            let _g = TestGuard;
                            let cfg = lock_safe(&st.config).clone();
                            let t0 = std::time::Instant::now();
                            let res = st.translator.translate_en_to_target_ex(&TranslateRequest {
                                text: "The vault door is open, grab the loot!",
                                source_lang: "en",
                                target_lang: &cfg.target_lang,
                                zone_key: "Subtitle",
                                mode: cfg.engine_mode,
                                mask_player_names: cfg.mask_player_names,
                                deepl_api_key: &cfg.deepl_api_key,
                                libretranslate_url: &cfg.libretranslate_url,
                                llm_api_url: &cfg.llm_api_url,
                                llm_api_key: &cfg.llm_api_key,
                                llm_model: &cfg.llm_model,
                                llm_system_prompt: &cfg.llm_system_prompt,
                            });
                            let ms = t0.elapsed().as_millis();
                            let prov = lock_safe(&st.translator.last_provider).clone();
                            let err = lock_safe(&st.translator.last_error).clone();
                            let text = match res {
                                Some(tr) => format!("✓ Başarılı ({ms} ms | {prov}):\r\n{tr}"),
                                None => format!("✗ Çeviri başarısız ({ms} ms).\r\nSon hata: {err}"),
                            };
                            let target = HWND(status_raw as *mut _);
                            unsafe {
                                if IsWindow(target).as_bool() {
                                    let wmsg = HSTRING::from(text);
                                    let _ = SetWindowTextW(target, PCWSTR(wmsg.as_ptr()));
                                }
                            }
                        });
                    }
                    6005 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = API_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut ApiSettingsCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Custom Glossary Editor Window (sozluk.json) ===
struct GlossaryCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    list_box: HWND,
    edit_en: HWND,
    edit_tr: HWND,
}
static GLOSS_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_glossary_view(ctx: &GlossaryCtx) {
    let entries = ctx.state.translator.list_glossary_entries();
    let mut text = format!("Toplam {} özel terim (sozluk.json):\r\n\r\n", entries.len());
    for (en, tr) in entries {
        text.push_str(&format!("{en}  →  {tr}\r\n"));
    }
    let wt = HSTRING::from(text);
    unsafe {
        let _ = SetWindowTextW(ctx.list_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_glossary_editor(state: Arc<SharedState>) {
    if let Ok(g) = GLOSS_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const GlossaryCtx);
                refresh_glossary_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(glossary_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrGlossary"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrGlossary"),
            w!("GTA 5 Online TR — Özel Sözlük Düzenleyici (sozluk.json)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            340,
            170,
            560,
            468,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let list_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            16,
            514,
            235,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(list_box);

        create_label(hwnd, hinst, "İngilizce Terim:", 16, 262, 240, 20);
        create_label(hwnd, hinst, "Türkçe Karşılık:", 274, 262, 240, 20);

        let edit_en = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            16,
            284,
            246,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_en);

        let edit_tr = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            274,
            284,
            256,
            26,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_tr);

        create_button(hwnd, hinst, 7001, "Ekle / Güncelle", 16, 326, 150, 32);
        create_button(hwnd, hinst, 7002, "Terimi Sil", 178, 326, 120, 32);
        create_button(hwnd, hinst, 7003, "Diskten Yenile", 310, 326, 120, 32);
        create_button(hwnd, hinst, 7004, "Kapat", 442, 326, 88, 32);
        create_button(
            hwnd,
            hinst,
            7005,
            "Topluluk Sözlüğü İçe Aktar (.json)",
            16,
            370,
            250,
            30,
        );
        create_button(
            hwnd,
            hinst,
            7006,
            "Sözlüğü Dışa Aktar (.json)",
            280,
            370,
            250,
            30,
        );

        let ctx = Box::new(GlossaryCtx {
            hwnd,
            state,
            list_box,
            edit_en,
            edit_tr,
        });
        refresh_glossary_view(&ctx);
        if let Ok(mut g) = GLOSS_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn glossary_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = GLOSS_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const GlossaryCtx);
                match id {
                    7001 => {
                        let en = read_edit_text(ctx.edit_en);
                        let tr = read_edit_text(ctx.edit_tr);
                        match ctx.state.translator.add_glossary_entry(&en, &tr) {
                            Ok(_) => {
                                let _ = SetWindowTextW(ctx.edit_en, w!(""));
                                let _ = SetWindowTextW(ctx.edit_tr, w!(""));
                                refresh_glossary_view(ctx);
                            }
                            Err(e) => show_info_box("Sözlük Hatası", &e, true),
                        }
                    }
                    7002 => {
                        let en = read_edit_text(ctx.edit_en);
                        match ctx.state.translator.remove_glossary_entry(&en) {
                            Ok(true) => {
                                let _ = SetWindowTextW(ctx.edit_en, w!(""));
                                refresh_glossary_view(ctx);
                            }
                            Ok(false) => show_info_box(
                                "Bulunamadı",
                                "Silmek için İngilizce terim kutusuna mevcut bir terim yazın.",
                                false,
                            ),
                            Err(e) => show_info_box("Sözlük Hatası", &e, true),
                        }
                    }
                    7003 => {
                        let _ = ctx.state.translator.reload_glossary();
                        refresh_glossary_view(ctx);
                    }
                    7004 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    7005 => {
                        if let Some(p) = pick_json_file_dialog(hwnd, false) {
                            match ctx.state.translator.import_merge_glossary_from(&p) {
                                Ok((added, total)) => {
                                    refresh_glossary_view(ctx);
                                    show_info_box(
                                        "Sözlük Birleştirildi ✓",
                                        &format!("{added} yeni terim eklendi (Toplam: {total})."),
                                        false,
                                    );
                                }
                                Err(e) => show_info_box("İçe Aktarma Hatası", &e, true),
                            }
                        }
                    }
                    7006 => {
                        if let Some(p) = pick_json_file_dialog(hwnd, true) {
                            match ctx.state.translator.export_glossary_to(&p) {
                                Ok(n) => show_info_box(
                                    "Dışa Aktarıldı ✓",
                                    &format!("{n} terim kaydedildi:\n{}", p.display()),
                                    false,
                                ),
                                Err(e) => show_info_box("Dışa Aktarma Hatası", &e, true),
                            }
                        }
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = GLOSS_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut GlossaryCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Scrollable Translation History, Cache Override & Export Window ===
struct HistoryCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    out_box: HWND,
    edit_src: HWND,
    edit_fix: HWND,
}
static HIST_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_history_view(ctx: &HistoryCtx) {
    let txt = lock_safe(&ctx.state.history).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_history_window(state: Arc<SharedState>) {
    if let Ok(g) = HIST_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const HistoryCtx);
                refresh_history_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(history_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrHistory"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrHistory"),
            w!("GTA Online Çeviri Geçmişi, Önbellek Düzeltme & Dışa Aktar"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            300,
            130,
            620,
            545,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let out_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            16,
            572,
            260,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        create_label(
            hwnd,
            hinst,
            "Yanlış Çeviriyi Düzelt & Önbelleğe Kilitle — Kaynak İngilizce:",
            16,
            286,
            420,
            20,
        );
        let edit_src = create_edit_box(hwnd, hinst, "", 16, 308, 572, 26);
        create_label(
            hwnd,
            hinst,
            "Doğru Çeviri (kalıcı önbelleğe yazılır):",
            16,
            342,
            340,
            20,
        );
        let edit_fix = create_edit_box(hwnd, hinst, "", 16, 364, 572, 26);

        create_button(hwnd, hinst, 8007, "Son Çeviriyi Doldur", 16, 402, 165, 30);
        create_button(hwnd, hinst, 8006, "Önbelleğe Kilitle ✓", 192, 402, 175, 30);

        create_button(hwnd, hinst, 8001, "Panoya Kopyala", 16, 452, 130, 32);
        create_button(hwnd, hinst, 8002, "Kaydet (.txt)", 156, 452, 120, 32);
        create_button(hwnd, hinst, 8003, "Temizle", 286, 452, 90, 32);
        create_button(hwnd, hinst, 8004, "Yenile", 386, 452, 92, 32);
        create_button(hwnd, hinst, 8005, "Kapat", 488, 452, 100, 32);

        let ctx = Box::new(HistoryCtx {
            hwnd,
            state,
            out_box,
            edit_src,
            edit_fix,
        });
        refresh_history_view(&ctx);
        if let Ok(mut g) = HIST_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn history_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = HIST_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const HistoryCtx);
                match id {
                    8001 => {
                        let txt = lock_safe(&ctx.state.history).format_text();
                        if set_clipboard_text(&txt) {
                            show_info_box("Kopyalandı", "Çeviri geçmişi panoya kopyalandı.", false);
                        }
                    }
                    8002 => {
                        let txt = lock_safe(&ctx.state.history).format_text();
                        let fname =
                            format!("ceviri_gecmisi_{}.txt", crate::tools::local_backup_stamp());
                        let path = ctx.state.base_dir.join(&fname);
                        match atomic_write_text(&path, &txt) {
                            Ok(()) => show_info_box(
                                "Kaydedildi",
                                &format!("Çeviri geçmişi kaydedildi:\n{}", path.display()),
                                false,
                            ),
                            Err(e) => show_info_box("Kayıt Hatası", &e, true),
                        }
                    }
                    8003 => {
                        lock_safe(&ctx.state.history).clear();
                        refresh_history_view(ctx);
                    }
                    8004 => refresh_history_view(ctx),
                    8005 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    8007 => {
                        if let Some(last) = lock_safe(&ctx.state.history).latest() {
                            let ws = HSTRING::from(last.source);
                            let wt = HSTRING::from(last.target);
                            let _ = SetWindowTextW(ctx.edit_src, PCWSTR(ws.as_ptr()));
                            let _ = SetWindowTextW(ctx.edit_fix, PCWSTR(wt.as_ptr()));
                        } else {
                            show_info_box("Bilgi", "Henüz geçmişte çeviri yok.", false);
                        }
                    }
                    8006 => {
                        let src = read_edit_text(ctx.edit_src);
                        let fix = read_edit_text(ctx.edit_fix);
                        let tl = lock_safe(&ctx.state.config).target_lang.clone();
                        match ctx.state.translator.pin_cache_override(&src, &tl, &fix) {
                            Ok(()) => show_info_box(
                                "Önbelleğe Kilitlendi ✓",
                                "Düzeltilmiş çeviri kalıcı önbelleğe kaydedildi. Aynı cümle bir daha geldiğinde 0 ms ile bu çeviri gösterilecek.",
                                false,
                            ),
                            Err(e) => show_info_box("Düzeltme Hatası", &e, true),
                        }
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = HIST_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut HistoryCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === In-App Game Notes Pad (gta_notlar.txt) ===
struct NotesCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_notes: HWND,
}
static NOTES_CTX: Mutex<usize> = Mutex::new(0);

unsafe fn read_edit_text_large(hwnd: HWND) -> String {
    let mut buf = vec![0u16; 32768];
    let len = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

pub fn open_notes_window(state: Arc<SharedState>) {
    if let Ok(g) = NOTES_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const NotesCtx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(notes_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrNotes"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let notes_path = state.base_dir.join("gta_notlar.txt");
    let initial = std::fs::read_to_string(&notes_path)
        .unwrap_or_else(|_| {
            "=== GTA ONLINE NOTLARIM ===\r\n\
             - Cayo Perico: Drenaj tüneli → Ana hedef → İkincil ganimet\r\n\
             - Gece Kulübü kasası her 48 dk'da bir birikir.\r\n\
             - Buraya kendi görev notlarınızı yazıp 'Kaydet'e tıklayın."
                .into()
        })
        .replace("\r\n", "\n")
        .replace('\n', "\r\n");

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrNotes"),
            w!("GTA 5 Online TR — Oyun İçi Not Defteri (gta_notlar.txt)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            180,
            580,
            430,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let winit = HSTRING::from(initial);
        let edit_notes = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            PCWSTR(winit.as_ptr()),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_MULTILINE as u32),
            16,
            16,
            532,
            310,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_notes);

        create_button(hwnd, hinst, 9001, "Notları Kaydet", 16, 340, 150, 32);
        create_button(hwnd, hinst, 9002, "Panoya Kopyala", 178, 340, 150, 32);
        create_button(hwnd, hinst, 9003, "Kapat", 448, 340, 100, 32);

        let ctx = Box::new(NotesCtx {
            hwnd,
            state,
            edit_notes,
        });
        if let Ok(mut g) = NOTES_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn notes_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = NOTES_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const NotesCtx);
                match id {
                    9001 => {
                        let txt = read_edit_text_large(ctx.edit_notes).replace("\r\n", "\n");
                        let path = ctx.state.base_dir.join("gta_notlar.txt");
                        match atomic_write_text(&path, &txt) {
                            Ok(()) => {
                                show_info_box("Kaydedildi", "Oyun notları kaydedildi ✓", false)
                            }
                            Err(e) => show_info_box("Kayıt Hatası", &e, true),
                        }
                    }
                    9002 => {
                        let txt = read_edit_text_large(ctx.edit_notes);
                        if set_clipboard_text(&txt) {
                            show_info_box("Kopyalandı", "Notlar panoya kopyalandı.", false);
                        }
                    }
                    9003 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = NOTES_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut NotesCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

// === Session Earnings Tracker Window (oturum_kazanc.json) ===
struct SessionCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    out_box: HWND,
    edit_label: HWND,
    edit_amt: HWND,
}
static SESS_CTX: Mutex<usize> = Mutex::new(0);

fn refresh_session_view(ctx: &SessionCtx) {
    let txt = lock_safe(&ctx.state.session).format_text();
    let wt = HSTRING::from(txt);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(wt.as_ptr()));
    }
}

pub fn open_session_window(state: Arc<SharedState>) {
    if let Ok(g) = SESS_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const SessionCtx);
                refresh_session_view(ctx);
                let _ = ShowWindow(ctx.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(ctx.hwnd);
            }
            return;
        }
    }
    static REG: std::sync::Once = std::sync::Once::new();
    REG.call_once(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(session_wnd_proc),
            hInstance: GetModuleHandleW(None).unwrap_or_default().into(),
            hIcon: load_app_icon(),
            lpszClassName: w!("GTA5OnlineTrSession"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrSession"),
            w!("GTA Online — Oturum Kazanç Takipçisi ($)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            330,
            180,
            560,
            455,
            HWND::default(),
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        if hwnd.0.is_null() {
            return;
        }
        enable_dark_titlebar(hwnd);

        let out_box = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_VSCROLL
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            16,
            514,
            215,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        create_label(hwnd, hinst, "Görev / Satış Adı:", 16, 242, 240, 20);
        create_label(hwnd, hinst, "Kazanç ($):", 274, 242, 130, 20);
        let edit_label = create_edit_box(hwnd, hinst, "Cayo Perico", 16, 264, 246, 26);
        let edit_amt = create_edit_box(hwnd, hinst, "1400000", 274, 264, 140, 26);
        create_button(hwnd, hinst, 9501, "+ Ekle", 424, 263, 106, 28);

        create_button(hwnd, hinst, 9510, "+Cayo $1.4M", 16, 304, 122, 30);
        create_button(hwnd, hinst, 9511, "+Casino $1.6M", 146, 304, 124, 30);
        create_button(hwnd, hinst, 9512, "+Asit $351K", 278, 304, 122, 30);
        create_button(hwnd, hinst, 9513, "+Kulüp $250K", 408, 304, 122, 30);

        create_button(hwnd, hinst, 9502, "Oturumu Sıfırla", 16, 356, 150, 32);
        create_button(hwnd, hinst, 9503, "Kapat", 430, 356, 100, 32);

        let ctx = Box::new(SessionCtx {
            hwnd,
            state,
            out_box,
            edit_label,
            edit_amt,
        });
        refresh_session_view(&ctx);
        if let Ok(mut g) = SESS_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

unsafe extern "system" fn session_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let ptr = SESS_CTX.lock().ok().map(|p| *p).unwrap_or(0);
            if ptr != 0 {
                let ctx = &*(ptr as *const SessionCtx);
                let spath = ctx.state.base_dir.join("oturum_kazanc.json");
                match id {
                    9501 => {
                        let lbl = read_edit_text(ctx.edit_label);
                        let amt = read_edit_text(ctx.edit_amt)
                            .replace(['.', ',', '$', ' '], "")
                            .parse::<i64>()
                            .unwrap_or(0);
                        if !lbl.trim().is_empty() && amt > 0 {
                            lock_safe(&ctx.state.session).add(&lbl, amt, &spath);
                            refresh_session_view(ctx);
                        }
                    }
                    9510 => {
                        lock_safe(&ctx.state.session).add("Cayo Perico Soygunu", 1_400_000, &spath);
                        refresh_session_view(ctx);
                    }
                    9511 => {
                        lock_safe(&ctx.state.session).add(
                            "Diamond Casino Soygunu",
                            1_600_000,
                            &spath,
                        );
                        refresh_session_view(ctx);
                    }
                    9512 => {
                        lock_safe(&ctx.state.session).add(
                            "Asit Laboratuvarı Satışı",
                            351_000,
                            &spath,
                        );
                        refresh_session_view(ctx);
                    }
                    9513 => {
                        lock_safe(&ctx.state.session).add("Gece Kulübü Kasası", 250_000, &spath);
                        refresh_session_view(ctx);
                    }
                    9502 => {
                        lock_safe(&ctx.state.session).clear(&spath);
                        refresh_session_view(ctx);
                    }
                    9503 => {
                        let _ = SendMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                    _ => {}
                }
            }
            return LRESULT(0);
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            return handle_dark_ctlcolor(wparam);
        }
        WM_CLOSE => {
            if let Ok(mut g) = SESS_CTX.lock() {
                if *g != 0 {
                    let _ = Box::from_raw(*g as *mut SessionCtx);
                    *g = 0;
                }
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
