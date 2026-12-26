use crate::audio::DubEngine;
use crate::config::{AppConfig, DubMode, EngineMode, FontScale, ZONE_KEYS};
use crate::mod_switcher::{inspect_status, switch_to_online, switch_to_story, GameModeStatus};
use crate::overlay::{OverlayManager, ZONE_SPECS};
use crate::tools::{
    calculate_heist, format_dollars, CooldownManager, HeistInput, TranslationHistory,
    COOLDOWN_PRESETS,
};
use crate::translate::Translator;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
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
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, GetWindowTextW, LoadIconW, MessageBoxW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetWindowTextW, ShowWindow, TrackPopupMenu, BM_GETCHECK,
    BM_SETCHECK, BS_AUTOCHECKBOX, BS_PUSHBUTTON, ES_AUTOHSCROLL, ES_MULTILINE, ES_READONLY,
    IDI_APPLICATION, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLORSTATIC, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_SETFONT, WNDCLASSW, WS_BORDER,
    WS_CAPTION, WS_CHILD, WS_EX_TOPMOST, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    WS_VSCROLL,
};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const WM_APPLY_TRANSLATION: u32 = WM_APP + 2;
pub const WM_HIDE_ZONE: u32 = WM_APP + 3;
pub const WM_HIDE_ALL: u32 = WM_APP + 4;
pub const WM_SHOW_BALLOON: u32 = WM_APP + 5;
pub const WM_REQUEST_EXIT: u32 = WM_APP + 6;

// Hotkey IDs
pub const HK_PAUSE: i32 = 1;
pub const HK_EXIT: i32 = 2;
pub const HK_HISTORY: i32 = 3;
pub const HK_QUICKCHAT: i32 = 4;
pub const HK_DUB: i32 = 5;
pub const HK_PANEL: i32 = 6;
pub const HK_HEIST: i32 = 7;

// Menu command IDs
const CMD_PANEL: usize = 1001;
const CMD_QUICKCHAT: usize = 1002;
const CMD_HEIST: usize = 1003;
const CMD_HISTORY: usize = 1004;
const CMD_DIAG: usize = 1005;
const CMD_WIREFRAME: usize = 1006;
const CMD_TEST: usize = 1007;
const CMD_PAUSE: usize = 1008;
const CMD_EXIT: usize = 1009;

const CMD_DUB_TOGGLE: usize = 1020;
const CMD_DUB_LOCAL: usize = 1021;
const CMD_DUB_PIPER: usize = 1022;
const CMD_DUB_NEURAL: usize = 1023;
const CMD_DUB_DUCK: usize = 1024;
const CMD_DUB_SKIP_OBJ: usize = 1025;
const CMD_DUB_TEST: usize = 1026;

const CMD_ZONE_BASE: usize = 1040; // +0..4
const CMD_ENG_AUTO: usize = 1050;
const CMD_ENG_ONLINE: usize = 1051;
const CMD_ENG_OLLAMA: usize = 1052;

const CMD_FONT_S: usize = 1060;
const CMD_FONT_M: usize = 1061;
const CMD_FONT_L: usize = 1062;
const CMD_COVER: usize = 1063;
const CMD_ALTTAB: usize = 1064;
const CMD_AUTOEXIT: usize = 1065;
const CMD_HUDBOX: usize = 1066;
const CMD_UPSCALE: usize = 1067;
const CMD_HIGHC: usize = 1068;

const CMD_MOD_STATUS: usize = 1080;
const CMD_MOD_ONLINE: usize = 1081;
const CMD_MOD_STORY: usize = 1082;
const CMD_BACKUP_ZIP: usize = 1085;

pub struct SharedState {
    pub base_dir: PathBuf,
    pub config: Mutex<AppConfig>,
    pub paused: Mutex<bool>,
    pub ocr_lang: String,
    pub ocr_is_english: bool,
    pub last_ocr_ms: Mutex<u128>,
    pub translator: Translator,
    pub dub: DubEngine,
    pub history: Mutex<TranslationHistory>,
    pub cooldowns: Mutex<CooldownManager>,
    pub pending_ui_events: Mutex<Vec<UiEvent>>,
}

pub enum UiEvent {
    ShowZone { key: String, text: String },
    HideZone { key: String },
    HideAll,
    Balloon { title: String, body: String },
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
                let _ = SetClipboardData(
                    13u32, /* CF_UNICODETEXT */
                    windows::Win32::Foundation::HANDLE(hmem.0),
                );
                let _ = CloseClipboard();
                return true;
            }
        }
        let _ = CloseClipboard();
        false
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

        let cfg = state.config.lock().unwrap().clone();
        let overlays = OverlayManager::new(&cfg);

        // Register global hotkeys (Ctrl+Alt+...)
        let mods = HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0);
        unsafe {
            let _ = RegisterHotKey(hwnd, HK_PAUSE, mods, 0x50); // P
            let _ = RegisterHotKey(hwnd, HK_EXIT, mods, 0x51); // Q
            let _ = RegisterHotKey(hwnd, HK_HISTORY, mods, 0x48); // H
            let _ = RegisterHotKey(hwnd, HK_QUICKCHAT, mods, 0x59); // Y
            let _ = RegisterHotKey(hwnd, HK_DUB, mods, 0x44); // D
            let _ = RegisterHotKey(hwnd, HK_PANEL, mods, 0x4D); // M
            let _ = RegisterHotKey(hwnd, HK_HEIST, mods, 0x4E); // N
        }

        // Add system tray icon
        add_tray_icon(hwnd);

        let mut boxed = Box::new(Self {
            hwnd,
            overlays,
            wireframe_until: None,
            test_until: None,
            state,
        });
        if let Ok(mut p) = TRAY_PTR.lock() {
            *p = (&mut *boxed as *mut TrayController) as usize;
        }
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
        let cfg = self.state.config.lock().unwrap().clone();
        for ev in events {
            match ev {
                UiEvent::ShowZone { key, text } => {
                    if self.test_until.is_none() {
                        self.overlays.show_text(&key, &text, &cfg);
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
        let cfg = self.state.config.lock().unwrap().clone();
        let paused = *self.state.paused.lock().unwrap();
        let active_zones = ZONE_KEYS
            .iter()
            .filter(|k| cfg.zones.get(**k).map(|z| z.enabled).unwrap_or(false))
            .count();

        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return 0;
            };
            let status_txt = if paused {
                "Durum: Duraklatıldı".to_string()
            } else {
                format!(
                    "Durum: Aktif ({active_zones} Bölge{})",
                    if cfg.dub_enabled { " + Dublaj" } else { "" }
                )
            };
            append_item(menu, 0, &status_txt, MF_GRAYED);
            let ocr_txt = format!(
                "OCR: {} {} | Önbellek: {} cümle",
                self.state.ocr_lang,
                if self.state.ocr_is_english {
                    "✓"
                } else {
                    "(en-US önerilir)"
                },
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

            // Zones submenu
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
                append_popup(menu, sub_zones, "Çeviri Bölgeleri (5 Bölge)");
            }

            // Engine submenu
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
                append_popup(menu, sub_eng, "Çeviri Motoru");
            }

            // Visuals & OCR submenu
            if let Ok(sub_vis) = CreatePopupMenu() {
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
                append_popup(menu, sub_vis, "Görünüm & OCR Ayarları");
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
                    "Temiz GTA Online Moduna Geç (%0 Ban Riski)",
                    MF_STRING,
                );
                append_item(sub_mod, CMD_MOD_STORY, "Modlu Hikaye Moduna Geç", MF_STRING);
                append_popup(menu, sub_mod, "GTA 5 Mod Geçişi (Online ↔ Hikaye)");
            }

            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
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
            CMD_QUICKCHAT => open_quick_chat(self.state.clone()),
            CMD_HEIST => open_heist_window(self.state.clone()),
            CMD_HISTORY => {
                let txt = self.state.history.lock().unwrap().format_text();
                show_info_box("GTA Online Çeviri Geçmişi (Son 30)", &txt, false);
            }
            CMD_DIAG => self.show_diagnostics(),
            CMD_WIREFRAME => {
                let cfg = self.state.config.lock().unwrap().clone();
                self.overlays.show_wireframes(&cfg);
                self.wireframe_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(5));
            }
            CMD_TEST => {
                let cfg = self.state.config.lock().unwrap().clone();
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                for spec in ZONE_SPECS {
                    if cfg.zones.get(spec.key).map(|z| z.enabled).unwrap_or(false) {
                        self.overlays.show_text(spec.key, spec.sample_text, &cfg);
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
                let mut cfg = self.state.config.lock().unwrap();
                cfg.dub_mode = mode;
                self.save_cfg(&cfg);
            }
            CMD_DUB_DUCK => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.audio_ducking = !cfg.audio_ducking;
                if !cfg.audio_ducking {
                    self.state.dub.ducker.restore_gta();
                }
                self.save_cfg(&cfg);
            }
            CMD_DUB_SKIP_OBJ => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.dub_skip_objectives = !cfg.dub_skip_objectives;
                self.save_cfg(&cfg);
            }
            CMD_DUB_TEST => {
                let cfg = self.state.config.lock().unwrap().clone();
                let sample = "Lester: Harika iş! Şimdi kaçış aracına bin ve polislerden kurtul.";
                self.test_until =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(4));
                self.overlays.show_text("Subtitle", sample, &cfg);
                let st = self.state.clone();
                std::thread::spawn(move || {
                    st.dub.speak_blocking(
                        sample,
                        "Lester: Nice work!",
                        "Subtitle",
                        cfg.dub_mode,
                        &cfg.piper_model,
                        cfg.dub_volume,
                        cfg.audio_ducking,
                        false,
                        true,
                    );
                });
            }

            c if (CMD_ZONE_BASE..CMD_ZONE_BASE + ZONE_KEYS.len()).contains(&c) => {
                let key = ZONE_KEYS[c - CMD_ZONE_BASE];
                let mut cfg = self.state.config.lock().unwrap();
                if let Some(z) = cfg.zones.get_mut(key) {
                    z.enabled = !z.enabled;
                    if !z.enabled {
                        self.overlays.hide_zone(key);
                    }
                }
                self.save_cfg(&cfg);
            }

            CMD_ENG_AUTO | CMD_ENG_ONLINE | CMD_ENG_OLLAMA => {
                let mode = match cmd {
                    CMD_ENG_ONLINE => EngineMode::OnlineOnly,
                    CMD_ENG_OLLAMA => EngineMode::OllamaFirst,
                    _ => EngineMode::Auto,
                };
                let mut cfg = self.state.config.lock().unwrap();
                cfg.engine_mode = mode;
                self.save_cfg(&cfg);
            }

            CMD_FONT_S | CMD_FONT_M | CMD_FONT_L => {
                let fs = match cmd {
                    CMD_FONT_S => FontScale::Kucuk,
                    CMD_FONT_L => FontScale::Buyuk,
                    _ => FontScale::Orta,
                };
                let mut cfg = self.state.config.lock().unwrap();
                cfg.font_scale = fs;
                self.save_cfg(&cfg);
                self.overlays.apply_visuals(&cfg);
            }
            CMD_COVER => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.cover_mode = !cfg.cover_mode;
                self.save_cfg(&cfg);
            }
            CMD_ALTTAB => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.only_when_gta_focus = !cfg.only_when_gta_focus;
                self.save_cfg(&cfg);
            }
            CMD_AUTOEXIT => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.auto_exit_with_gta = !cfg.auto_exit_with_gta;
                self.save_cfg(&cfg);
            }
            CMD_HUDBOX => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.hud_box_filter = !cfg.hud_box_filter;
                self.save_cfg(&cfg);
            }
            CMD_UPSCALE => {
                let mut cfg = self.state.config.lock().unwrap();
                cfg.upscale_small_ocr = !cfg.upscale_small_ocr;
                self.save_cfg(&cfg);
            }
            CMD_HIGHC => {
                let mut cfg = self.state.config.lock().unwrap();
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

    fn toggle_pause(&mut self) {
        let mut p = self.state.paused.lock().unwrap();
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
            let mut cfg = self.state.config.lock().unwrap();
            cfg.dub_enabled = !cfg.dub_enabled;
            if !cfg.dub_enabled {
                self.state.dub.stop_playback();
                self.state.dub.stop_worker();
            }
            self.save_cfg(&cfg);
            cfg.dub_enabled
        };
        let cfg = self.state.config.lock().unwrap().clone();
        self.test_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
        let msg = if enabled {
            "AI Türkçe Dublaj AÇIK (Altyazı ve Telefon)"
        } else {
            "AI Türkçe Dublaj KAPALI"
        };
        self.overlays.show_text("Subtitle", msg, &cfg);
    }

    fn show_diagnostics(&self) {
        let cfg = self.state.config.lock().unwrap().clone();
        let ms = *self.state.last_ocr_ms.lock().unwrap();
        let prov = self.state.translator.last_provider.lock().unwrap().clone();
        let err = self.state.translator.last_error.lock().unwrap().clone();
        let dub_eng = self.state.dub.last_engine.lock().unwrap().clone();
        let _ = self.state.translator.reload_glossary();
        let body = format!(
            "=== KISAYOLLAR ===\n\
            Ctrl+Alt+M : Kontrol Paneli\n\
            Ctrl+Alt+Y : Hızlı Sohbet (TR → EN)\n\
            Ctrl+Alt+N : Soygun Hesaplayıcı & Sayaçlar\n\
            Ctrl+Alt+D : AI Dublaj Aç / Kapat\n\
            Ctrl+Alt+H : Çeviri Geçmişi (Son 30)\n\
            Ctrl+Alt+P : Duraklat / Devam Et\n\
            Ctrl+Alt+Q : Kapat\n\n\
            === SİSTEM DURUMU (Rust Native) ===\n\
            Ekran : {}x{} | Yazı: {} | Capture Exclude: {}\n\
            OCR Dili : {} (Son hız: {} ms)\n\
            HUD Kutu Filtresi : {}\n\
            Çeviri Motoru : {} (Son: {})\n\
            Önbellek / Sözlük : {} cümle / {} terim\n\
            AI Dublaj : {} (Son ses: {})\n\
            Son Hata : {}",
            cfg.screen_width,
            cfg.screen_height,
            cfg.font_scale.label(),
            self.overlays.can_exclude_capture,
            self.state.ocr_lang,
            ms,
            if cfg.hud_box_filter {
                "Açık"
            } else {
                "Kapalı"
            },
            cfg.engine_mode.label(),
            prov,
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
        let cfg = self.state.config.lock().unwrap().clone();
        let game_dir = PathBuf::from(&cfg.gta_game_dir);
        let backup_dir = self.state.base_dir.join("Yedek_Modlar");
        let running = crate::capture::is_gta_window_open();

        match action {
            "status" => {
                let msg = match inspect_status(&game_dir, &backup_dir) {
                    GameModeStatus::CleanOnline { backed_up_count } => format!(
                        "Durum: [TEMİZ ONLINE MODU]\n\nOyun klasörü tamamen temiz (%0 ban riski).\nYedekte bekleyen mod öğesi: {backed_up_count}\nKlasör: {}",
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
                    &format!("{n} mod öğesi güvenle yedeklendi.\nGTA Online'a güvenle girebilirsiniz (%0 ban riski)."),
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

fn add_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: unsafe { LoadIconW(None, IDI_APPLICATION).unwrap_or_default() },
        ..Default::default()
    };
    write_utf16_slice(
        &mut nid.szTip,
        "GTA 5 Online Türkçe Çeviri & AI Dublaj (Rust)",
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
    let ptr = TRAY_PTR.lock().ok().map(|p| *p).unwrap_or(0);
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
                    _ => {}
                }
                return LRESULT(0);
            }
            WM_APPLY_TRANSLATION | WM_HIDE_ZONE | WM_HIDE_ALL | WM_SHOW_BALLOON => {
                ctrl.drain_ui_events();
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

// === Native Dark-Titlebar Quick Chat Dialog (Ctrl+Alt+Y) ===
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
            w!("GTA Online Hızlı Sohbet (Türkçe → İngilizce)"),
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
            w!("Türkçe mesaj yazıp 'Çevir & Kopyala'ya tıklayın — otomatik panoya kopyalanır."),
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
                    if !txt.trim().is_empty() {
                        if let Some(en) = ctx.state.translator.translate_tr_to_en(&txt, true) {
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

// === Native Dark-Titlebar Control Panel Window (Ctrl+Alt+M) ===
struct ControlPanelCtx {
    hwnd: HWND,
    state: Arc<SharedState>,
    chk_zones: Vec<(String, HWND)>,
    chk_cover: HWND,
    chk_alttab: HWND,
    chk_hudbox: HWND,
    chk_dub: HWND,
    chk_duck: HWND,
    chk_skip_obj: HWND,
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
            lpszClassName: w!("GTA5OnlineTrPanel"),
            hbrBackground: dialog_dark_brush(),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });

    let cfg = state.config.lock().unwrap().clone();
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST,
            w!("GTA5OnlineTrPanel"),
            w!("GTA 5 Online TR — Kontrol Paneli (Rust Native)"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            320,
            180,
            520,
            440,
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
            let h = create_checkbox(hwnd, hinst, 3000 + i, spec.title, 18, y, 240, en);
            chk_zones.push((spec.key.to_string(), h));
            y += 28;
        }

        let chk_cover = create_checkbox(
            hwnd,
            hinst,
            3010,
            "İngilizce Metnin Üstünü Ört",
            18,
            174,
            240,
            cfg.cover_mode,
        );
        let chk_alttab = create_checkbox(
            hwnd,
            hinst,
            3011,
            "Yalnızca GTA 5 Öndeyken Çevir",
            18,
            202,
            240,
            cfg.only_when_gta_focus,
        );
        let chk_hudbox = create_checkbox(
            hwnd,
            hinst,
            3012,
            "HUD Kutu Filtresi (3D Tabela Engeli)",
            18,
            230,
            260,
            cfg.hud_box_filter,
        );

        let chk_dub = create_checkbox(
            hwnd,
            hinst,
            3020,
            "AI Türkçe Dublaj Aktif (Ctrl+Alt+D)",
            18,
            268,
            280,
            cfg.dub_enabled,
        );
        let chk_duck = create_checkbox(
            hwnd,
            hinst,
            3021,
            "Dublajda GTA Sesini Kıs (Audio Ducking)",
            18,
            296,
            300,
            cfg.audio_ducking,
        );
        let chk_skip_obj = create_checkbox(
            hwnd,
            hinst,
            3022,
            "Kısa Görev Hedeflerini Seslendirme",
            18,
            324,
            300,
            cfg.dub_skip_objectives,
        );

        // Quick action buttons on right
        let buttons = [
            (3101usize, "Hızlı Sohbet (Ctrl+Alt+Y)", 290, 18),
            (3102usize, "Soygun & Sayaçlar (Ctrl+Alt+N)", 290, 56),
            (3103usize, "Temiz Online Moduna Geç", 290, 94),
            (3104usize, "Modlu Hikaye Moduna Geç", 290, 132),
            (3105usize, "Ayarları Kaydet & Kapat", 290, 354),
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
                200,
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
            chk_alttab,
            chk_hudbox,
            chk_dub,
            chk_duck,
            chk_skip_obj,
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
                } else if id == 3103 || id == 3104 {
                    let cfg = ctx.state.config.lock().unwrap().clone();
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
                    let mut cfg = ctx.state.config.lock().unwrap();
                    for (key, h) in &ctx.chk_zones {
                        if let Some(z) = cfg.zones.get_mut(key) {
                            z.enabled = is_checked(*h);
                        }
                    }
                    cfg.cover_mode = is_checked(ctx.chk_cover);
                    cfg.only_when_gta_focus = is_checked(ctx.chk_alttab);
                    cfg.hud_box_filter = is_checked(ctx.chk_hudbox);
                    cfg.dub_enabled = is_checked(ctx.chk_dub);
                    cfg.audio_ducking = is_checked(ctx.chk_duck);
                    cfg.dub_skip_objectives = is_checked(ctx.chk_skip_obj);
                    if !cfg.dub_enabled {
                        ctx.state.dub.stop_playback();
                        ctx.state.dub.stop_worker();
                    }
                    let _ = cfg.save_atomic(&ctx.state.base_dir.join("altyazi_ayar.json"));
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

// === Soygun Payı Hesaplayıcı & Cooldown Sayaç Penceresi (Ctrl+Alt+N) ===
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
                        );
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
                        );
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
                        );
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
