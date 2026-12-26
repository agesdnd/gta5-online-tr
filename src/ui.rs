use crate::audio::DubEngine;
use crate::config::{
    is_run_at_startup, set_run_at_startup, target_lang_name, AppConfig, CaptureMode, DubMode,
    EngineMode, FontScale, TARGET_LANGS, ZONE_KEYS,
};
use crate::mod_switcher::{inspect_status, switch_to_online, switch_to_story, GameModeStatus};
use crate::overlay::{OverlayManager, ZONE_SPECS};
use crate::snip::{select_screen_region, show_snip_result_popup};
use crate::tools::{
    calculate_heist, format_dollars, CooldownManager, HeistInput, TranslationHistory,
    COOLDOWN_PRESETS,
};
use crate::translate::{TranslateRequest, Translator};
use crate::updater::{check_github_latest, is_newer, CURRENT_VERSION};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, SetBkColor, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_NORMAL, HBRUSH, HDC, HFONT,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL,
};
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, GetWindowTextW, LoadIconW, MessageBoxW, PostMessageW, PostQuitMessage,
    RegisterClassW, SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, TrackPopupMenu,
    BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON, ES_AUTOHSCROLL, ES_MULTILINE,
    ES_READONLY, IDI_APPLICATION, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_YESNO, MF_CHECKED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SW_SHOW, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CTLCOLORBTN, WM_CTLCOLORSTATIC, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_SETFONT,
    WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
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

const CMD_MOD_STATUS: usize = 1080;
const CMD_MOD_ONLINE: usize = 1081;
const CMD_MOD_STORY: usize = 1082;
const CMD_BACKUP_ZIP: usize = 1085;

const CMD_LANG_BASE: usize = 1100; // +0..TARGET_LANGS.len()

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

        // Register 9 global hotkeys (Ctrl+Alt+...)
        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0);
        unsafe {
            let _ = RegisterHotKey(hwnd, HK_PAUSE, mods, 0x50); // P
            let _ = RegisterHotKey(hwnd, HK_EXIT, mods, 0x51); // Q
            let _ = RegisterHotKey(hwnd, HK_HISTORY, mods, 0x48); // H
            let _ = RegisterHotKey(hwnd, HK_QUICKCHAT, mods, 0x59); // Y
            let _ = RegisterHotKey(hwnd, HK_DUB, mods, 0x44); // D
            let _ = RegisterHotKey(hwnd, HK_PANEL, mods, 0x4D); // M
            let _ = RegisterHotKey(hwnd, HK_HEIST, mods, 0x4E); // N
            let _ = RegisterHotKey(hwnd, HK_REGION, mods, 0x52); // R
            let _ = RegisterHotKey(hwnd, HK_SNIP, mods, 0x54); // T
        }

        add_tray_icon(hwnd);

        let mut boxed = Box::new(Self {
            hwnd,
            overlays,
            wireframe_until: None,
            test_until: None,
            state,
        });
        *lock_safe(&TRAY_PTR) = (&mut *boxed as *mut TrayController) as usize;
        boxed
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
                format!("v{CURRENT_VERSION} — Duraklatıldı")
            } else {
                format!(
                    "v{CURRENT_VERSION} — Aktif ({active_zones} Bölge{} | {backend})",
                    if cfg.dub_enabled { " + Dublaj" } else { "" }
                )
            };
            append_item(menu, 0, &status_txt, MF_GRAYED);
            let ocr_txt = format!(
                "OCR: {} {} | Dil: {} | Önbellek: {}",
                self.state.ocr_lang,
                if self.state.ocr_is_english {
                    "✓"
                } else {
                    "(en-US önerilir)"
                },
                target_lang_name(&cfg.target_lang),
                self.state.translator.cache_count()
            );
            append_item(menu, 0, &ocr_txt, MF_GRAYED);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            append_item(
                menu,
                CMD_PANEL,
                "Kontrol Panelini Aç (Ctrl+Alt+M)",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_SNIP,
                "Anlık Menü / Ekran Çevirisi (Ctrl+Alt+T)",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_QUICKCHAT,
                "Hızlı Sohbet: TR → EN (Ctrl+Alt+Y)",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HEIST,
                "Soygun Hesaplayıcı & Sayaçlar (Ctrl+Alt+N)",
                MF_STRING,
            );
            append_item(
                menu,
                CMD_HISTORY,
                "Çeviri Geçmişi - Son 30 (Ctrl+Alt+H)",
                MF_STRING,
            );
            append_item(menu, CMD_DIAG, "Tanılama & Kısayol Rehberi", MF_STRING);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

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
                    "Sinematik Kutusuz Altyazı (Siyah Kenarlıklı)",
                    cfg.cinematic_subtitles,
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
                let _ = AppendMenuW(sub_vis, MF_SEPARATOR, 0, PCWSTR::null());
                append_check(
                    sub_vis,
                    CMD_STARTUP_TOGGLE,
                    "Windows ile Otomatik Başlat",
                    is_run_at_startup(),
                );
                append_popup(menu, sub_vis, "Görünüm, Yakalama & OCR");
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
            append_item(menu, CMD_BACKUP_ZIP, "Ayarları Yedekle (.zip)", MF_STRING);
            append_item(menu, CMD_TEST, "Test Göster (Tüm Bölgeler)", MF_STRING);
            append_item(
                menu,
                CMD_PAUSE,
                "Duraklat / Devam Et (Ctrl+Alt+P)",
                MF_STRING,
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            append_item(menu, CMD_EXIT, "Kapat (Ctrl+Alt+Q)", MF_STRING);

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
            CMD_HISTORY => {
                let txt = lock_safe(&self.state.history).format_text();
                show_info_box("GTA Online Çeviri Geçmişi (Son 30)", &txt, false);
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
                    chrono::Local::now().format("%Y%m%d_%H%M")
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
        let translated = self
            .state
            .translator
            .translate_en_to_target_ex(&TranslateRequest {
                text: trimmed,
                target_lang: &cfg.target_lang,
                zone_key: "Snip",
                mode: cfg.engine_mode,
                mask_player_names: cfg.mask_player_names,
                deepl_api_key: &cfg.deepl_api_key,
                libretranslate_url: &cfg.libretranslate_url,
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
        let _ = self.state.translator.reload_glossary();
        let body = format!(
            "=== KISAYOLLAR (9 Adet) ===\n\
            Ctrl+Alt+M : Kontrol Paneli\n\
            Ctrl+Alt+R : Alt Altyazı Bölgesini Fareyle Seç\n\
            Ctrl+Alt+T : Anlık Menü / Ekran Çevirisi\n\
            Ctrl+Alt+Y : Hızlı Sohbet (TR → EN)\n\
            Ctrl+Alt+N : Soygun Hesaplayıcı & Sayaçlar\n\
            Ctrl+Alt+D : AI Dublaj Aç / Kapat\n\
            Ctrl+Alt+H : Çeviri Geçmişi (Son 30)\n\
            Ctrl+Alt+P : Duraklat / Devam Et\n\
            Ctrl+Alt+Q : Kapat\n\n\
            === SİSTEM DURUMU (Rust v{CURRENT_VERSION}) ===\n\
            Monitör : {}x{} (x={}, y={}) | Capture Exclude: {}\n\
            Yakalama Motoru : {backend} (Mod: {})\n\
            Özel Tam Ekran : {} | Watchdog Restart: {restarts}\n\
            OCR Dili : {} (Son hız: {} ms) | Hedef Dil: {}\n\
            Sinematik Mod : {} | HUD Kutu Filtresi: {}\n\
            Çeviri Motoru : {} (Son: {})\n\
            Resmi/Özel API : DeepL {} | LibreTranslate {}\n\
            Gizlilik : Oyuncu Maskeleme={} | Python Köprü={}\n\
            Önbellek / Sözlük : {} cümle / {} terim\n\
            AI Dublaj : {} (Son ses: {})\n\
            Son Hata : {}",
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
            if cfg.cinematic_subtitles {
                "Açık"
            } else {
                "Kapalı"
            },
            if cfg.hud_box_filter {
                "Açık"
            } else {
                "Kapalı"
            },
            cfg.engine_mode.label(),
            prov,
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

// === Quick Chat Dialog (Ctrl+Alt+Y) ===
struct QuickChatCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    edit_in: HWND,
    edit_out: HWND,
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

    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrQuickChat"),
            w!("GTA Online Hızlı Sohbet (Kendi Dilin → İngilizce)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            350,
            260,
            520,
            270,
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

        let edit_in = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            16,
            18,
            365,
            28,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_in);

        if let Ok(btn) = CreateWindowExW(
            Default::default(),
            w!("BUTTON"),
            w!("Çevir & Kopyala"),
            WS_CHILD
                | WS_VISIBLE
                | WS_TABSTOP
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
            390,
            18,
            106,
            28,
            hwnd,
            windows::Win32::UI::WindowsAndMessaging::HMENU(2001 as *mut _),
            hinst,
            None,
        ) {
            apply_dialog_font(btn);
        }

        let edit_out = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!("Mesaj yazıp 'Çevir & Kopyala'ya tıklayın — otomatik İngilizce panoya kopyalanır."),
            WS_CHILD
                | WS_VISIBLE
                | WS_BORDER
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                    (ES_MULTILINE | ES_READONLY) as u32,
                ),
            16,
            56,
            480,
            56,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(edit_out);

        let presets = [
            (2010usize, "Dostum / Ateş Etme"),
            (2011usize, "Soyguna Gel"),
            (2012usize, "Bekle Geliyorum"),
            (2013usize, "Satış Yardımı"),
            (2014usize, "Teşekkürler"),
        ];
        for (idx, (id, label)) in presets.iter().enumerate() {
            let x = 16 + ((idx % 3) as i32) * 162;
            let y = 128 + ((idx / 3) as i32) * 38;
            let wl = HSTRING::from(*label);
            if let Ok(b) = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                x,
                y,
                154,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(*id as *mut _),
                hinst,
                None,
            ) {
                apply_dialog_font(b);
            }
        }

        let ctx = Box::new(QuickChatCtx {
            hwnd,
            state,
            edit_in,
            edit_out,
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
                let preset_en = match id {
                    2010 => Some("Friendly, please don't shoot!"),
                    2011 => Some("Anyone up for a heist?"),
                    2012 => Some("Wait for me, I'm on my way!"),
                    2013 => Some("Can anyone help with a sell mission?"),
                    2014 => Some("Thanks bro, appreciate it!"),
                    _ => None,
                };
                if let Some(en) = preset_en {
                    set_clipboard_text(en);
                    let w = HSTRING::from(format!("Panoya kopyalandı: {en}"));
                    let _ = SetWindowTextW(ctx.edit_out, PCWSTR(w.as_ptr()));
                } else if id == 2001 {
                    let mut buf = [0u16; 512];
                    let len = GetWindowTextW(ctx.edit_in, &mut buf);
                    let txt = String::from_utf16_lossy(&buf[..len.max(0) as usize]);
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
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let title_str = format!("GTA 5 Online TR — Kontrol Paneli (v{CURRENT_VERSION})");
        let title_w = HSTRING::from(title_str);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrPanel"),
            PCWSTR(title_w.as_ptr()),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            160,
            540,
            515,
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
            (3106usize, "Anlık Ekran Çevir (Ctrl+Alt+T)", 306, 18),
            (3101usize, "Hızlı Sohbet (Ctrl+Alt+Y)", 306, 56),
            (3102usize, "Soygun & Sayaçlar (Ctrl+Alt+N)", 306, 94),
            (3103usize, "Temiz Online Moduna Geç", 306, 132),
            (3104usize, "Modlu Hikaye Moduna Geç", 306, 170),
            (3107usize, "Kurulum / Sistem Kontrolü", 306, 208),
            (3108usize, "Güncellemeleri Denetle", 306, 246),
            (3105usize, "Kaydet & Kapat", 306, 430),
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

// === Heist Cut Calculator & Cooldown Timers Window (Ctrl+Alt+N) ===
struct HeistCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    out_box: HWND,
}
static HEIST_CTX: Mutex<usize> = Mutex::new(0);

pub fn open_heist_window(state: Arc<SharedState>) {
    if let Ok(g) = HEIST_CTX.lock() {
        if *g != 0 {
            unsafe {
                let ctx = &*(*g as *const HeistCtx);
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
            w!("GTA Online — Soygun Payı Hesaplayıcı & Cooldown Sayaçları"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            340,
            200,
            540,
            400,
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
            492,
            210,
            hwnd,
            None,
            hinst,
            None,
        )
        .unwrap_or_default();
        apply_dialog_font(out_box);

        let presets = [
            (4001usize, "Cayo Pembe Elmas (85/15)"),
            (4002usize, "Casino Elmas (50/50)"),
            (4003usize, "Cayo Solo Sayaç Başlat (144dk)"),
            (4004usize, "Gece Kulübü Kasası (48dk)"),
            (4005usize, "Bunker Sayaç (140dk)"),
            (4006usize, "Sayaç Durumunu Yenile"),
        ];
        for (i, (id, lbl)) in presets.iter().enumerate() {
            let x = 16 + ((i % 2) as i32) * 250;
            let y = 240 + ((i / 2) as i32) * 38;
            let wl = HSTRING::from(*lbl);
            if let Ok(b) = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(wl.as_ptr()),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(BS_PUSHBUTTON as u32),
                x,
                y,
                240,
                30,
                hwnd,
                windows::Win32::UI::WindowsAndMessaging::HMENU(*id as *mut _),
                hinst,
                None,
            ) {
                apply_dialog_font(b);
            }
        }

        let ctx = Box::new(HeistCtx {
            hwnd,
            state,
            out_box,
        });
        render_heist_summary(&ctx, 1_300_000.0, 450_000.0, false, 12.0, [85, 15, 0, 0]);
        if let Ok(mut g) = HEIST_CTX.lock() {
            *g = Box::into_raw(ctx) as usize;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

fn render_heist_summary(ctx: &HeistCtx, base: f64, sec: f64, hard: bool, fee: f64, cuts: [u32; 4]) {
    let r = calculate_heist(&HeistInput {
        base_loot: base,
        secondary_loot: sec,
        hard_mode: hard,
        fee_percent: fee,
        cuts,
    });
    let mut s = format!(
        "=== SOYGUN PAYI HESAPLAYICI ===\r\n\
         Brüt Ganimet : {}  |  Kesinti (%{fee}): -{}\r\n\
         Net Dağıtım  : {}  |  Toplam Pay: %{}\r\n\
         Host (%{})    : {}  |  Oyuncu 2 (%{}) : {}\r\n\r\n\
         === AKTİF COOLDOWN SAYAÇLARI ===\r\n",
        format_dollars(r.gross),
        format_dollars(r.fee_amount),
        format_dollars(r.net),
        r.total_cut_pct,
        cuts[0],
        format_dollars(r.player_payouts[0]),
        cuts[1],
        format_dollars(r.player_payouts[1]),
    );
    if let Ok(cd) = ctx.state.cooldowns.lock() {
        for p in COOLDOWN_PRESETS {
            s.push_str(&format!("{:<36} : {}\r\n", p.name, cd.remaining_str(p.key)));
        }
    }
    let w = HSTRING::from(s);
    unsafe {
        let _ = SetWindowTextW(ctx.out_box, PCWSTR(w.as_ptr()));
    }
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
                    4001 => render_heist_summary(
                        ctx,
                        1_300_000.0,
                        450_000.0,
                        false,
                        12.0,
                        [85, 15, 0, 0],
                    ),
                    4002 => {
                        render_heist_summary(ctx, 3_290_000.0, 0.0, false, 25.0, [50, 50, 0, 0])
                    }
                    4003 => {
                        if let Ok(mut cd) = ctx.state.cooldowns.lock() {
                            cd.start("CayoSolo", "Cayo Perico (Solo Bekleme)", 144, &tpath);
                        }
                        render_heist_summary(
                            ctx,
                            1_300_000.0,
                            450_000.0,
                            false,
                            12.0,
                            [85, 15, 0, 0],
                        )
                    }
                    4004 => {
                        if let Ok(mut cd) = ctx.state.cooldowns.lock() {
                            cd.start("Nightclub", "Gece Kulübü Kasası", 48, &tpath);
                        }
                        render_heist_summary(
                            ctx,
                            1_300_000.0,
                            450_000.0,
                            false,
                            12.0,
                            [85, 15, 0, 0],
                        )
                    }
                    4005 => {
                        if let Ok(mut cd) = ctx.state.cooldowns.lock() {
                            cd.start("Bunker", "Bunker Üretim / İkmal", 140, &tpath);
                        }
                        render_heist_summary(
                            ctx,
                            1_300_000.0,
                            450_000.0,
                            false,
                            12.0,
                            [85, 15, 0, 0],
                        )
                    }
                    4006 => render_heist_summary(
                        ctx,
                        1_300_000.0,
                        450_000.0,
                        false,
                        12.0,
                        [85, 15, 0, 0],
                    ),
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
