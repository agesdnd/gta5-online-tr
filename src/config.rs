use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

pub const ZONE_KEYS: [&str; 5] = ["Subtitle", "TopLeft", "Feed", "Chat", "Phone"];

pub const FONT_FAMILIES: &[&str] = &["Segoe UI", "Bahnschrift", "Arial", "Consolas"];

pub const TARGET_LANGS: &[(&str, &str)] = &[
    ("tr", "Türkçe"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("pl", "Polski"),
    ("ar", "العربية"),
];

pub fn target_lang_name(code: &str) -> &'static str {
    TARGET_LANGS
        .iter()
        .find(|(c, _)| c.eq_ignore_ascii_case(code))
        .map(|(_, n)| *n)
        .unwrap_or("Türkçe")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZoneRect {
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontScale {
    Kucuk,
    Orta,
    Buyuk,
}

impl FontScale {
    pub fn delta_pt(self) -> f32 {
        match self {
            FontScale::Kucuk => -2.0,
            FontScale::Orta => 0.0,
            FontScale::Buyuk => 3.0,
        }
    }
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            FontScale::Kucuk => "Küçük",
            FontScale::Orta => "Orta",
            FontScale::Buyuk => "Büyük",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineMode {
    Auto,
    OnlineOnly,
    OllamaFirst,
    OllamaOnly,
}

impl EngineMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            EngineMode::Auto => "Otomatik (DeepL/Libre → Google → MyMemory → Ollama)",
            EngineMode::OnlineOnly => "Yalnızca Çevrimiçi (DeepL/Libre → Google → MyMemory)",
            EngineMode::OllamaFirst => "Yerel AI Öncelikli (Ollama CPU → Çevrimiçi)",
            EngineMode::OllamaOnly => "Gizlilik Modu: Yalnızca Yerel Ollama (İnternetsiz)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DubMode {
    Local,
    Piper,
    Neural,
}

impl DubMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            DubMode::Local => "Windows Yerel Ses (Dahili, 0 ms)",
            DubMode::Piper => "Piper Yerel AI (~90 ms, Opsiyonel Python)",
            DubMode::Neural => "Edge Bulut AI (Ahmet/Emel, Opsiyonel Python)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CaptureMode {
    #[default]
    Auto,
    Dxgi,
    Gdi,
}

pub const HOTKEY_KEYS: &[(&str, &str, &str)] = &[
    ("Panel", "Kontrol Paneli (M)", "Control Panel (M)"),
    ("Snip", "Anlık Ekran Çevir (T)", "Screen Snip (T)"),
    ("Region", "Bölge Seçici (R)", "Region Picker (R)"),
    ("QuickChat", "Hızlı Sohbet (Y)", "Quick Chat (Y)"),
    ("Heist", "Soygun & Sayaçlar (N)", "Heist & Timers (N)"),
    ("Dub", "AI Dublaj (D)", "AI Dubbing (D)"),
    ("History", "Çeviri Geçmişi (H)", "Translation History (H)"),
    ("Pause", "Duraklat / Devam (P)", "Pause / Resume (P)"),
    ("Exit", "Programı Kapat (Q)", "Exit App (Q)"),
];

pub fn default_hotkey_char(action_key: &str) -> char {
    match action_key {
        "Panel" => 'M',
        "Snip" => 'T',
        "Region" => 'R',
        "QuickChat" => 'Y',
        "Heist" => 'N',
        "Dub" => 'D',
        "History" => 'H',
        "Pause" => 'P',
        "Exit" => 'Q',
        _ => 'M',
    }
}

/// Returns the effective uppercase ASCII alphanumeric hotkey character for an action,
/// honoring any valid single-char entry in `cfg.hotkey_overrides`.
pub fn effective_hotkey_char(cfg: &AppConfig, action_key: &str) -> char {
    if let Some(raw) = cfg.hotkey_overrides.get(action_key) {
        let mut chars = raw.trim().chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            let up = c.to_ascii_uppercase();
            if up.is_ascii_uppercase() || up.is_ascii_digit() {
                return up;
            }
        }
    }
    default_hotkey_char(action_key)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TargetGame {
    #[default]
    Gta5,
    Rdr2,
    AnyWindow,
    Custom(String),
}

impl TargetGame {
    pub fn matches_title(&self, title: &str) -> bool {
        let t = title.trim();
        if t.is_empty() || t.starts_with("GTA 5 Online TR") || t.starts_with("GTA Online") {
            return false;
        }
        match self {
            TargetGame::Gta5 => {
                t.eq_ignore_ascii_case("Grand Theft Auto V")
                    || t.eq_ignore_ascii_case("Grand Theft Auto V Enhanced")
            }
            TargetGame::Rdr2 => t.eq_ignore_ascii_case("Red Dead Redemption 2"),
            TargetGame::AnyWindow => true,
            TargetGame::Custom(needle) => {
                let n = needle.trim();
                !n.is_empty() && t.to_lowercase().contains(&n.to_lowercase())
            }
        }
    }

    pub fn label(&self, lang: UiLang) -> String {
        match (self, lang) {
            (TargetGame::Gta5, UiLang::Tr) => "GTA 5 / GTA Online (Varsayılan)".into(),
            (TargetGame::Gta5, UiLang::En | UiLang::Pack) => "GTA 5 / GTA Online (Default)".into(),
            (TargetGame::Rdr2, UiLang::Tr) => "Red Dead Redemption 2 / RDO".into(),
            (TargetGame::Rdr2, UiLang::En | UiLang::Pack) => "Red Dead Redemption 2 / RDO".into(),
            (TargetGame::AnyWindow, UiLang::Tr) => {
                "Evrensel Mod (Herhangi Bir Oyun/Pencere)".into()
            }
            (TargetGame::AnyWindow, UiLang::En | UiLang::Pack) => {
                "Universal Mode (Any Game / Window)".into()
            }
            (TargetGame::Custom(s), _) => format!("Özel Pencere: {s}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiLang {
    #[default]
    Tr,
    En,
    Pack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SubtitleTheme {
    #[default]
    ClassicWhite,
    GtaYellow,
    HighContrast,
}

impl SubtitleTheme {
    /// Win32 COLORREF (0x00BBGGRR) for foreground subtitle text.
    pub fn text_rgb(self) -> u32 {
        match self {
            SubtitleTheme::ClassicWhite => 0x00FFFFFF,
            SubtitleTheme::GtaYellow => 0x005CE0FF, // #FFE05C warm GTA yellow
            SubtitleTheme::HighContrast => 0x0000FFFF, // #FFFF00 pure accessibility yellow
        }
    }

    /// Win32 COLORREF (0x00BBGGRR) for boxed overlay background.
    pub fn bg_rgb(self) -> u32 {
        match self {
            SubtitleTheme::ClassicWhite => 0x00140E0E,
            SubtitleTheme::GtaYellow => 0x00120E0C,
            SubtitleTheme::HighContrast => 0x00000000,
        }
    }

    pub fn label(self, lang: UiLang) -> &'static str {
        match (self, lang) {
            (SubtitleTheme::ClassicWhite, UiLang::Tr) => "Klasik Beyaz (Varsayılan)",
            (SubtitleTheme::ClassicWhite, UiLang::En | UiLang::Pack) => "Classic White (Default)",
            (SubtitleTheme::GtaYellow, UiLang::Tr) => "GTA Sarısı (Oyun Stili)",
            (SubtitleTheme::GtaYellow, UiLang::En | UiLang::Pack) => "GTA Yellow (Game Style)",
            (SubtitleTheme::HighContrast, UiLang::Tr) => "Yüksek Kontrast (Erişilebilirlik)",
            (SubtitleTheme::HighContrast, UiLang::En | UiLang::Pack) => {
                "High Contrast (Accessibility)"
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HotkeyModifier {
    #[default]
    CtrlAlt,
    CtrlShift,
    AltShift,
}

impl HotkeyModifier {
    pub fn prefix(self) -> &'static str {
        match self {
            HotkeyModifier::CtrlAlt => "Ctrl+Alt",
            HotkeyModifier::CtrlShift => "Ctrl+Shift",
            HotkeyModifier::AltShift => "Alt+Shift",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppProfile {
    StoryMission,
    OnlineFreemode,
    StreamerPrivacy,
}

impl AppProfile {
    pub fn label(self) -> &'static str {
        match self {
            AppProfile::StoryMission => "Hikaye & Soygun Odaklı (Sinematik + Diyalog)",
            AppProfile::OnlineFreemode => "Online Serbest Dolaşım (5 Bölge + Maskeleme)",
            AppProfile::StreamerPrivacy => "Yayın & Tam Gizlilik (Sadece Ollama, Sohbet Kapalı)",
        }
    }
}

impl CaptureMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            CaptureMode::Auto => "Otomatik (DXGI GPU → GDI Yedek)",
            CaptureMode::Dxgi => "DXGI Masaüstü Çoğaltma (GPU)",
            CaptureMode::Gdi => "GDI (BitBlt - Klasik)",
        }
    }
}

pub fn default_quick_chat_presets() -> Vec<(String, String)> {
    vec![
        (
            "Dostum / Ateş Etme".into(),
            "Friendly, please don't shoot!".into(),
        ),
        ("Soyguna Gel".into(), "Anyone up for a heist?".into()),
        (
            "Cayo 85/15 Hazır".into(),
            "Cayo Perico ready, 85/15 cut — anyone in?".into(),
        ),
        (
            "Bekle Geliyorum".into(),
            "Wait for me, I'm on my way!".into(),
        ),
        (
            "Satış Yardımı".into(),
            "Can anyone help with a sell mission?".into(),
        ),
        ("Araca Bin".into(), "Get in my vehicle, I'll drive!".into()),
        (
            "Gizli Gidelim".into(),
            "Let's stay stealthy, don't alert the guards!".into(),
        ),
        ("Hazırım Başlat".into(), "I'm ready, you can launch!".into()),
        ("Kısa AFK".into(), "BRB 2 mins, quick AFK!".into()),
        ("Teşekkürler".into(), "Thanks bro, appreciate it!".into()),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub monitor_left: i32,
    pub monitor_top: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub target_lang: String,
    pub source_ocr_lang: String,
    pub ui_lang: UiLang,
    pub ui_lang_pack: String,
    pub target_game: TargetGame,
    pub font_family: String,
    pub subtitle_theme: SubtitleTheme,
    pub hotkey_modifier: HotkeyModifier,
    pub disabled_hotkeys: Vec<String>,
    pub hotkey_overrides: BTreeMap<String, String>,
    pub font_scale_pct: u32,
    pub read_time_scale_pct: u32,
    pub ocr_min_quality: f32,
    pub gamepad_hotkeys: bool,
    pub stream_output: bool,
    pub cover_mode: bool,
    pub cinematic_subtitles: bool,
    pub dynamic_read_time: bool,
    pub subtitle_two_line_history: bool,
    pub dual_pass_ocr: bool,
    pub clipboard_translate: bool,
    pub track_game_window: bool,
    pub capture_mode: CaptureMode,
    pub check_updates: bool,
    pub only_when_gta_focus: bool,
    pub auto_exit_with_gta: bool,
    pub high_contrast_ocr: bool,
    pub upscale_small_ocr: bool,
    pub hud_box_filter: bool,
    pub font_scale: FontScale,
    pub opacity: f64,
    pub engine_mode: EngineMode,
    pub ollama_model: String,
    pub mask_player_names: bool,
    pub allow_custom_dub_script: bool,
    pub stt_enabled: bool,
    pub stt_model: String,
    pub allow_custom_stt_script: bool,
    pub deepl_api_key: String,
    pub libretranslate_url: String,
    pub llm_api_url: String,
    pub llm_api_key: String,
    pub llm_model: String,
    pub llm_system_prompt: String,
    pub dub_enabled: bool,
    pub dub_mode: DubMode,
    pub piper_model: String,
    pub dub_volume: f32,
    pub audio_ducking: bool,
    pub dub_skip_objectives: bool,
    pub gta_game_dir: String,
    pub quick_chat_presets: Vec<(String, String)>,
    pub zones: BTreeMap<String, ZoneRect>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::default_for_monitor(0, 0, 1920, 1080)
    }
}

impl AppConfig {
    #[allow(dead_code)]
    pub fn default_for_screen(w: i32, h: i32) -> Self {
        Self::default_for_monitor(0, 0, w, h)
    }

    /// Computes default zones respecting both multi-monitor offsets and ultrawide 16:9 HUD safe area.
    pub fn default_for_monitor(left: i32, top: i32, w: i32, h: i32) -> Self {
        let w = w.max(800);
        let h = h.max(600);
        let aspect = w as f64 / h as f64;
        let (safe_x, safe_w) = if aspect > 1.90 {
            let sw = ((h as f64) * 16.0 / 9.0).round() as i32;
            (left + (w - sw) / 2, sw)
        } else {
            (left, w)
        };

        let mut zones = BTreeMap::new();
        zones.insert(
            "Subtitle".into(),
            ZoneRect {
                enabled: true,
                x: safe_x + (safe_w as f64 * 0.16) as i32,
                y: top + (h as f64 * 0.82) as i32,
                width: (safe_w as f64 * 0.68) as i32,
                height: (h as f64 * 0.13) as i32,
            },
        );
        zones.insert(
            "TopLeft".into(),
            ZoneRect {
                enabled: true,
                x: safe_x + (safe_w as f64 * 0.01) as i32,
                y: top + (h as f64 * 0.02) as i32,
                width: (safe_w as f64 * 0.27) as i32,
                height: (h as f64 * 0.24) as i32,
            },
        );
        zones.insert(
            "Feed".into(),
            ZoneRect {
                enabled: true,
                x: safe_x + (safe_w as f64 * 0.01) as i32,
                y: top + (h as f64 * 0.54) as i32,
                width: (safe_w as f64 * 0.23) as i32,
                height: (h as f64 * 0.24) as i32,
            },
        );
        zones.insert(
            "Chat".into(),
            ZoneRect {
                enabled: false,
                x: safe_x + (safe_w as f64 * 0.66) as i32,
                y: top + (h as f64 * 0.22) as i32,
                width: (safe_w as f64 * 0.33) as i32,
                height: (h as f64 * 0.26) as i32,
            },
        );
        zones.insert(
            "Phone".into(),
            ZoneRect {
                enabled: true,
                x: safe_x + (safe_w as f64 * 0.77) as i32,
                y: top + (h as f64 * 0.50) as i32,
                width: (safe_w as f64 * 0.21) as i32,
                height: (h as f64 * 0.43) as i32,
            },
        );

        Self {
            version: 2,
            monitor_left: left,
            monitor_top: top,
            screen_width: w,
            screen_height: h,
            target_lang: "tr".into(),
            source_ocr_lang: "en-US".into(),
            ui_lang: UiLang::Tr,
            ui_lang_pack: String::new(),
            target_game: TargetGame::Gta5,
            font_family: "Segoe UI".into(),
            subtitle_theme: SubtitleTheme::ClassicWhite,
            hotkey_modifier: HotkeyModifier::CtrlAlt,
            disabled_hotkeys: Vec::new(),
            hotkey_overrides: BTreeMap::new(),
            font_scale_pct: 100,
            read_time_scale_pct: 100,
            ocr_min_quality: 0.50,
            gamepad_hotkeys: false,
            stream_output: false,
            cover_mode: true,
            cinematic_subtitles: false,
            dynamic_read_time: true,
            subtitle_two_line_history: false,
            dual_pass_ocr: true,
            clipboard_translate: false,
            track_game_window: true,
            capture_mode: CaptureMode::Auto,
            check_updates: true,
            only_when_gta_focus: true,
            auto_exit_with_gta: true,
            high_contrast_ocr: false,
            upscale_small_ocr: true,
            hud_box_filter: true,
            font_scale: FontScale::Orta,
            opacity: 0.88,
            engine_mode: EngineMode::Auto,
            ollama_model: "qwen3:8b".into(),
            mask_player_names: true,
            allow_custom_dub_script: false,
            stt_enabled: false,
            stt_model: "base.en".into(),
            allow_custom_stt_script: false,
            deepl_api_key: String::new(),
            libretranslate_url: String::new(),
            llm_api_url: String::new(),
            llm_api_key: String::new(),
            llm_model: String::new(),
            llm_system_prompt: String::new(),
            dub_enabled: false,
            dub_mode: DubMode::Local,
            piper_model: "tr_TR-fahrettin-medium".into(),
            dub_volume: 0.75,
            audio_ducking: true,
            dub_skip_objectives: false,
            gta_game_dir: detect_default_gta_dir(),
            quick_chat_presets: default_quick_chat_presets(),
            zones,
        }
    }

    pub fn reset_zones_for_monitor(&mut self, left: i32, top: i32, w: i32, h: i32) {
        let fresh = Self::default_for_monitor(left, top, w, h);
        self.monitor_left = left;
        self.monitor_top = top;
        self.screen_width = w.max(800);
        self.screen_height = h.max(600);
        for key in ZONE_KEYS {
            let was_enabled = self
                .zones
                .get(key)
                .map(|z| z.enabled)
                .unwrap_or(fresh.zones[key].enabled);
            let mut z = fresh.zones[key].clone();
            z.enabled = was_enabled;
            self.zones.insert(key.to_string(), z);
        }
    }

    /// Applies one of the 3 curated presets while preserving user's zone geometry & API keys.
    pub fn apply_profile(&mut self, profile: AppProfile) {
        let set_zone = |zones: &mut BTreeMap<String, ZoneRect>, key: &str, enabled: bool| {
            if let Some(z) = zones.get_mut(key) {
                z.enabled = enabled;
            }
        };
        match profile {
            AppProfile::StoryMission => {
                set_zone(&mut self.zones, "Subtitle", true);
                set_zone(&mut self.zones, "TopLeft", true);
                set_zone(&mut self.zones, "Feed", false);
                set_zone(&mut self.zones, "Chat", false);
                set_zone(&mut self.zones, "Phone", true);
                self.cinematic_subtitles = true;
                self.hud_box_filter = true;
                self.dub_skip_objectives = false;
                self.audio_ducking = true;
            }
            AppProfile::OnlineFreemode => {
                for k in ZONE_KEYS {
                    set_zone(&mut self.zones, k, true);
                }
                self.cinematic_subtitles = false;
                self.hud_box_filter = true;
                self.dub_skip_objectives = true;
                self.mask_player_names = true;
                self.audio_ducking = true;
            }
            AppProfile::StreamerPrivacy => {
                set_zone(&mut self.zones, "Subtitle", true);
                set_zone(&mut self.zones, "TopLeft", true);
                set_zone(&mut self.zones, "Feed", true);
                set_zone(&mut self.zones, "Chat", false);
                set_zone(&mut self.zones, "Phone", true);
                self.engine_mode = EngineMode::OllamaOnly;
                self.mask_player_names = true;
                self.cinematic_subtitles = true;
                self.dub_enabled = false;
            }
        }
    }

    #[allow(dead_code)]
    pub fn clamp_to_screen(&mut self, cur_w: i32, cur_h: i32) {
        self.clamp_to_monitor(self.monitor_left, self.monitor_top, cur_w, cur_h);
    }

    pub fn clamp_to_monitor(&mut self, cur_left: i32, cur_top: i32, cur_w: i32, cur_h: i32) {
        let cur_w = cur_w.max(800);
        let cur_h = cur_h.max(600);
        let old_left = self.monitor_left;
        let old_top = self.monitor_top;
        let old_w = if self.screen_width > 200 {
            self.screen_width as f64
        } else {
            cur_w as f64
        };
        let old_h = if self.screen_height > 200 {
            self.screen_height as f64
        } else {
            cur_h as f64
        };
        let sx = cur_w as f64 / old_w;
        let sy = cur_h as f64 / old_h;
        let changed = (sx - 1.0).abs() > 0.01
            || (sy - 1.0).abs() > 0.01
            || old_left != cur_left
            || old_top != cur_top;

        let defaults = Self::default_for_monitor(cur_left, cur_top, cur_w, cur_h);
        for key in ZONE_KEYS {
            let z = self
                .zones
                .entry(key.to_string())
                .or_insert_with(|| defaults.zones[key].clone());
            if changed {
                let rel_x = (z.x - old_left) as f64 * sx;
                let rel_y = (z.y - old_top) as f64 * sy;
                z.x = cur_left + rel_x.round() as i32;
                z.y = cur_top + rel_y.round() as i32;
                z.width = (z.width as f64 * sx).round() as i32;
                z.height = (z.height as f64 * sy).round() as i32;
            }
            z.width = z.width.clamp(80, cur_w - 10);
            z.height = z.height.clamp(25, cur_h - 10);
            z.x = z.x.clamp(cur_left, cur_left + cur_w - z.width);
            z.y = z.y.clamp(cur_top, cur_top + cur_h - z.height);
        }
        self.monitor_left = cur_left;
        self.monitor_top = cur_top;
        self.screen_width = cur_w;
        self.screen_height = cur_h;
        self.opacity = self.opacity.clamp(0.50, 1.0);
        self.dub_volume = self.dub_volume.clamp(0.10, 1.0);
        self.font_scale_pct = self.font_scale_pct.clamp(70, 160);
        self.read_time_scale_pct = self.read_time_scale_pct.clamp(50, 200);
        self.ocr_min_quality = self.ocr_min_quality.clamp(0.0, 0.95);
        if self.target_lang.trim().is_empty() {
            self.target_lang = "tr".into();
        }
        if self.source_ocr_lang.trim().is_empty() {
            self.source_ocr_lang = "en-US".into();
        }
        if self.font_family.trim().is_empty() {
            self.font_family = "Segoe UI".into();
        }
        if self.quick_chat_presets.is_empty() {
            self.quick_chat_presets = default_quick_chat_presets();
        }
    }

    pub fn load_or_default(
        path: &Path,
        cur_left: i32,
        cur_top: i32,
        cur_w: i32,
        cur_h: i32,
    ) -> Self {
        let mut cfg = if let Ok(raw) = fs::read_to_string(path) {
            serde_json::from_str::<AppConfig>(&raw)
                .unwrap_or_else(|_| Self::default_for_monitor(cur_left, cur_top, cur_w, cur_h))
        } else {
            Self::default_for_monitor(cur_left, cur_top, cur_w, cur_h)
        };
        if !cfg.deepl_api_key.is_empty() {
            match crate::secrets::unprotect(&cfg.deepl_api_key) {
                Ok(plain) => cfg.deepl_api_key = plain,
                Err(e) => {
                    crate::applog::warn(&format!("DeepL DPAPI decrypt failed (cleared): {e}"));
                    cfg.deepl_api_key.clear();
                }
            }
        }
        if !cfg.llm_api_key.is_empty() {
            match crate::secrets::unprotect(&cfg.llm_api_key) {
                Ok(plain) => cfg.llm_api_key = plain,
                Err(e) => {
                    crate::applog::warn(&format!("LLM DPAPI decrypt failed (cleared): {e}"));
                    cfg.llm_api_key.clear();
                }
            }
        }
        cfg.clamp_to_monitor(cur_left, cur_top, cur_w, cur_h);
        cfg
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let mut to_save = self.clone();
        if !to_save.deepl_api_key.is_empty() {
            to_save.deepl_api_key = match crate::secrets::protect(&to_save.deepl_api_key) {
                Ok(enc) => enc,
                Err(e) => {
                    crate::applog::warn(&format!("DeepL DPAPI protect failed (omitted): {e}"));
                    String::new()
                }
            };
        }
        if !to_save.llm_api_key.is_empty() {
            to_save.llm_api_key = match crate::secrets::protect(&to_save.llm_api_key) {
                Ok(enc) => enc,
                Err(e) => {
                    crate::applog::warn(&format!("LLM DPAPI protect failed (omitted): {e}"));
                    String::new()
                }
            };
        }
        let json = serde_json::to_string_pretty(&to_save).map_err(|e| e.to_string())?;
        atomic_write_text(path, &json)
    }
}

pub fn atomic_write_text(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, content.as_bytes()).map_err(|e| e.to_string())?;
    fs::copy(&tmp, path).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    Ok(())
}

pub fn app_data_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let test_dir = dir.to_path_buf();
            if fs::metadata(&test_dir)
                .map(|m| !m.permissions().readonly())
                .unwrap_or(false)
            {
                return test_dir;
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn detect_default_gta_dir() -> String {
    let candidates = [
        r"C:\Program Files\Epic Games\GTAVEnhanced",
        r"C:\Program Files (x86)\Steam\steamapps\common\Grand Theft Auto V Enhanced",
        r"C:\Program Files\Rockstar Games\Grand Theft Auto V Enhanced",
        r"C:\Program Files\Epic Games\GTAV",
        r"C:\Program Files (x86)\Steam\steamapps\common\Grand Theft Auto V",
    ];
    for c in candidates {
        if Path::new(c).exists() {
            return c.to_string();
        }
    }
    candidates[0].to_string()
}

const RUN_SUBKEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("GTA5OnlineTR");

pub fn is_run_at_startup() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_QUERY_VALUE, &mut hkey).is_err() {
            return false;
        }
        let mut size = 0u32;
        let ok = RegQueryValueExW(hkey, RUN_VALUE, None, None, None, Some(&mut size)).is_ok()
            && size > 2;
        let _ = RegCloseKey(hkey);
        ok
    }
}

pub fn set_run_at_startup(enabled: bool) -> Result<(), String> {
    unsafe {
        let mut hkey = HKEY::default();
        RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, 0, KEY_SET_VALUE, &mut hkey)
            .ok()
            .map_err(|e| format!("Kayıt defteri açılamadı: {e}"))?;
        let res = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let quoted = format!("\"{}\"", exe.display());
            let wide = HSTRING::from(quoted);
            let bytes =
                std::slice::from_raw_parts(wide.as_ptr() as *const u8, (wide.len() + 1) * 2);
            RegSetValueExW(hkey, RUN_VALUE, 0, REG_SZ, Some(bytes))
                .ok()
                .map_err(|e| format!("Başlangıç kaydı yazılamadı: {e}"))
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VALUE);
            Ok(())
        };
        let _ = RegCloseKey(hkey);
        res
    }
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Pure-Rust standard PKZIP (Store / method 0, IEEE CRC-32) archive writer.
/// Zero external `zip` crate dependency, immune to symlink/SUID/header-mismatch CVEs.
pub fn write_pkzip_entries(
    entries: &[(String, Vec<u8>)],
    dest_zip: &Path,
) -> Result<usize, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut count = 0usize;

    for (name, payload) in entries {
        let local_offset = out.len() as u32;
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(payload);
        let size = payload.len() as u32;

        // Local file header (PK\x03\x04)
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method: Stored (0)
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(payload);

        // Central directory header (PK\x01\x02)
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&0u16.to_le_bytes()); // method: Stored (0)
        central.extend_from_slice(&0u16.to_le_bytes()); // mod time
        central.extend_from_slice(&0u16.to_le_bytes()); // mod date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        count += 1;
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory (PK\x05\x06)
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk number
    out.extend_from_slice(&0u16.to_le_bytes()); // cd start disk
    out.extend_from_slice(&(count as u16).to_le_bytes());
    out.extend_from_slice(&(count as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len

    let tmp = dest_zip.with_extension("zip.tmp");
    fs::write(&tmp, &out).map_err(|e| e.to_string())?;
    fs::copy(&tmp, dest_zip).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    Ok(count)
}

fn scrubbed_config_bytes(path: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(path).ok()?;
    if let Ok(mut cfg) = serde_json::from_slice::<AppConfig>(&bytes) {
        cfg.deepl_api_key.clear();
        cfg.llm_api_key.clear();
        Some(serde_json::to_vec_pretty(&cfg).unwrap_or(bytes))
    } else {
        Some(bytes)
    }
}

pub fn backup_settings_zip(base_dir: &Path, dest_zip: &Path) -> Result<usize, String> {
    let files = [
        "altyazi_ayar.json",
        "sozluk.json",
        "telaffuz.json",
        "gta_notlar.txt",
        "sayaclar.json",
        "oturum_kazanc.json",
        "ceviri_onbellek.json",
    ];
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for name in files {
        let p = base_dir.join(name);
        if !p.exists() {
            continue;
        }
        let payload = if name == "altyazi_ayar.json" {
            let Some(b) = scrubbed_config_bytes(&p) else {
                continue;
            };
            b
        } else {
            let Ok(b) = fs::read(&p) else {
                continue;
            };
            b
        };
        entries.push((name.to_string(), payload));
    }
    write_pkzip_entries(&entries, dest_zip)
}

/// Builds a scrubbed bug-report archive (`diagnostics.txt`, scrubbed `altyazi_ayar.json`,
/// `logs/app.log*`, and `crash.log*`) safe to attach to GitHub Issues.
pub fn build_bug_report_zip(
    base_dir: &Path,
    diagnostics_txt: &str,
    dest_zip: &Path,
) -> Result<usize, String> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    entries.push((
        "diagnostics.txt".into(),
        crate::applog::scrub_secrets(diagnostics_txt).into_bytes(),
    ));
    let cfg_path = base_dir.join("altyazi_ayar.json");
    if let Some(b) = scrubbed_config_bytes(&cfg_path) {
        entries.push(("altyazi_ayar.json".into(), b));
    }
    let logs_dir = base_dir.join("logs");
    if let Ok(rd) = fs::read_dir(&logs_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    if fname.starts_with("app.log") {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            entries.push((
                                format!("logs/{fname}"),
                                crate::applog::scrub_secrets(&raw).into_bytes(),
                            ));
                        }
                    }
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(base_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    if fname.starts_with("crash.log") {
                        if let Ok(raw) = fs::read_to_string(&p) {
                            entries.push((
                                fname.to_string(),
                                crate::applog::scrub_secrets(&raw).into_bytes(),
                            ));
                        }
                    }
                }
            }
        }
    }
    write_pkzip_entries(&entries, dest_zip)
}

#[allow(dead_code)]
pub fn restore_settings_zip(base_dir: &Path, src_zip: &Path) -> Result<usize, String> {
    const MAX_ENTRY_BYTES: usize = 10 * 1024 * 1024;
    let allowed = [
        "altyazi_ayar.json",
        "sozluk.json",
        "telaffuz.json",
        "gta_notlar.txt",
        "sayaclar.json",
        "oturum_kazanc.json",
        "ceviri_onbellek.json",
    ];
    let data = fs::read(src_zip).map_err(|e| e.to_string())?;
    let mut pos = 0usize;
    let mut restored = 0usize;

    while pos + 30 <= data.len() {
        let sig = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        if sig != 0x0403_4B50 {
            break;
        }
        let method = u16::from_le_bytes([data[pos + 8], data[pos + 9]]);
        let expected_crc = u32::from_le_bytes([
            data[pos + 14],
            data[pos + 15],
            data[pos + 16],
            data[pos + 17],
        ]);
        let comp_size = u32::from_le_bytes([
            data[pos + 18],
            data[pos + 19],
            data[pos + 20],
            data[pos + 21],
        ]) as usize;
        let name_len = u16::from_le_bytes([data[pos + 26], data[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([data[pos + 28], data[pos + 29]]) as usize;

        let name_start = pos + 30;
        let data_start = name_start
            .checked_add(name_len)
            .and_then(|v| v.checked_add(extra_len))
            .ok_or_else(|| "Geçersiz ZIP başlığı".to_string())?;
        let data_end = data_start
            .checked_add(comp_size)
            .ok_or_else(|| "Geçersiz ZIP boyutu".to_string())?;
        if data_end > data.len() || comp_size > MAX_ENTRY_BYTES {
            return Err("ZIP kaydı bozuk veya boyut sınırını aşıyor".into());
        }

        let name = std::str::from_utf8(&data[name_start..name_start + name_len]).unwrap_or("");
        if method == 0 && allowed.contains(&name) {
            let payload = &data[data_start..data_end];
            if crc32_ieee(payload) != expected_crc {
                return Err(format!("ZIP CRC-32 doğrulaması başarısız: {name}"));
            }
            let dst = base_dir.join(name);
            let tmp = dst.with_extension("tmp");
            fs::write(&tmp, payload).map_err(|e| e.to_string())?;
            fs::copy(&tmp, &dst).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
            restored += 1;
        }
        pos = data_end;
    }
    Ok(restored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_and_clamps_zones_on_resolution_change() {
        let mut cfg = AppConfig::default_for_screen(1920, 1080);
        cfg.clamp_to_screen(2560, 1440);
        assert_eq!(cfg.screen_width, 2560);
        assert_eq!(cfg.screen_height, 1440);
        let sub = &cfg.zones["Subtitle"];
        assert!(sub.x >= 0 && sub.x + sub.width <= 2560);
        assert!(sub.y >= 0 && sub.y + sub.height <= 1440);
        assert!(sub.width > 1500);
    }

    #[test]
    fn ultrawide_centers_zones_in_16_9_safe_area() {
        let cfg = AppConfig::default_for_monitor(0, 0, 3440, 1440);
        let safe_w = 2560;
        let safe_x = (3440 - safe_w) / 2; // 440
        for key in ZONE_KEYS {
            let z = &cfg.zones[key];
            assert!(z.x >= safe_x, "{key} x={} < safe_x={safe_x}", z.x);
            assert!(
                z.x + z.width <= safe_x + safe_w,
                "{key} right={} > {}",
                z.x + z.width,
                safe_x + safe_w
            );
        }
    }

    #[test]
    fn secondary_monitor_offset_applied_to_all_zones() {
        let cfg = AppConfig::default_for_monitor(1920, 0, 1920, 1080);
        for key in ZONE_KEYS {
            let z = &cfg.zones[key];
            assert!(z.x >= 1920, "{key} x={} < 1920", z.x);
            assert!(
                z.x + z.width <= 3840,
                "{key} right={} > 3840",
                z.x + z.width
            );
        }
    }

    #[test]
    fn backup_and_restore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut cfg = AppConfig::default_for_screen(1920, 1200);
        cfg.deepl_api_key = "secret-test-key:fx".into();
        cfg.llm_api_key = "sk-secret-llm-key".into();
        cfg.save_atomic(&dir.join("altyazi_ayar.json")).unwrap();
        fs::write(dir.join("gta_notlar.txt"), "Cayo Perico").unwrap();

        let zpath = dir.join("backup.zip");
        let n = backup_settings_zip(&dir, &zpath).unwrap();
        assert_eq!(n, 2);

        fs::remove_file(dir.join("gta_notlar.txt")).unwrap();
        fs::remove_file(dir.join("altyazi_ayar.json")).unwrap();
        let r = restore_settings_zip(&dir, &zpath).unwrap();
        assert_eq!(r, 2);
        assert_eq!(
            fs::read_to_string(dir.join("gta_notlar.txt")).unwrap(),
            "Cayo Perico"
        );
        // Secret API keys must NEVER be exported into ZIP backups
        let restored_cfg: AppConfig =
            serde_json::from_str(&fs::read_to_string(dir.join("altyazi_ayar.json")).unwrap())
                .unwrap();
        assert!(restored_cfg.deepl_api_key.is_empty());
        assert!(restored_cfg.llm_api_key.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn profiles_apply_expected_presets() {
        let mut cfg = AppConfig::default_for_screen(1920, 1080);
        cfg.deepl_api_key = "keep-me:fx".into();

        cfg.apply_profile(AppProfile::StoryMission);
        assert!(cfg.cinematic_subtitles);
        assert!(cfg.zones["Subtitle"].enabled);
        assert!(!cfg.zones["Chat"].enabled);
        assert!(!cfg.zones["Feed"].enabled);
        assert!(!cfg.dub_skip_objectives);

        cfg.apply_profile(AppProfile::OnlineFreemode);
        assert!(!cfg.cinematic_subtitles);
        assert!(cfg.zones["Chat"].enabled);
        assert!(cfg.zones["Feed"].enabled);
        assert!(cfg.dub_skip_objectives);
        assert!(cfg.mask_player_names);

        cfg.apply_profile(AppProfile::StreamerPrivacy);
        assert_eq!(cfg.engine_mode, EngineMode::OllamaOnly);
        assert!(!cfg.zones["Chat"].enabled);
        assert!(!cfg.dub_enabled);
        assert!(cfg.mask_player_names);
        // Preserves user secrets across profile switches
        assert_eq!(cfg.deepl_api_key, "keep-me:fx");
    }

    #[test]
    fn subtitle_themes_and_hotkey_modifiers_have_distinct_values() {
        assert_ne!(
            SubtitleTheme::ClassicWhite.text_rgb(),
            SubtitleTheme::GtaYellow.text_rgb()
        );
        assert_eq!(SubtitleTheme::HighContrast.bg_rgb(), 0x00000000);
        assert_eq!(HotkeyModifier::CtrlAlt.prefix(), "Ctrl+Alt");
        assert_eq!(HotkeyModifier::CtrlShift.prefix(), "Ctrl+Shift");
        assert_eq!(HotkeyModifier::AltShift.prefix(), "Alt+Shift");
    }

    #[test]
    fn saved_config_file_never_contains_plaintext_keys() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_dpapi_cfg_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("altyazi_ayar.json");

        let mut cfg = AppConfig::default_for_screen(1920, 1080);
        cfg.deepl_api_key = "11112222-3333-4444-5555-666677778888:fx".into();
        cfg.llm_api_key = "sk-super-secret-token-xyz".into();
        cfg.save_atomic(&cfg_path).unwrap();

        let raw = fs::read_to_string(&cfg_path).unwrap();
        assert!(!raw.contains("11112222-3333-4444-5555-666677778888"));
        assert!(!raw.contains("sk-super-secret-token-xyz"));
        assert!(raw.contains("dpapi:"));

        let reloaded = AppConfig::load_or_default(&cfg_path, 0, 0, 1920, 1080);
        assert_eq!(
            reloaded.deepl_api_key,
            "11112222-3333-4444-5555-666677778888:fx"
        );
        assert_eq!(reloaded.llm_api_key, "sk-super-secret-token-xyz");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bug_report_zip_contains_diagnostics_and_scrubs_secrets() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_bugrep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("logs")).unwrap();
        let mut cfg = AppConfig::default_for_screen(1920, 1080);
        cfg.deepl_api_key = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee:fx".into();
        cfg.llm_api_key = "sk-bugreport-secret-key".into();
        cfg.save_atomic(&dir.join("altyazi_ayar.json")).unwrap();
        fs::write(
            dir.join("logs").join("app.log"),
            "[2026-12-27] INFO started Bearer topsecret123\n",
        )
        .unwrap();

        let zpath = dir.join("hata_raporu.zip");
        let n = build_bug_report_zip(&dir, "DIAG OK Ver=1.9.0", &zpath).unwrap();
        assert!(n >= 3);
        let raw_bytes = fs::read(&zpath).unwrap();
        let raw_lossy = String::from_utf8_lossy(&raw_bytes);
        assert!(raw_lossy.contains("diagnostics.txt"));
        assert!(raw_lossy.contains("DIAG OK Ver=1.9.0"));
        assert!(!raw_lossy.contains("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"));
        assert!(!raw_lossy.contains("sk-bugreport-secret-key"));
        assert!(!raw_lossy.contains("topsecret123"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn effective_hotkey_char_respects_overrides_and_validates() {
        let mut cfg = AppConfig::default_for_screen(1920, 1080);
        assert_eq!(effective_hotkey_char(&cfg, "Panel"), 'M');
        assert_eq!(effective_hotkey_char(&cfg, "Exit"), 'Q');
        cfg.hotkey_overrides.insert("Panel".into(), "k".into());
        cfg.hotkey_overrides.insert("Snip".into(), "7".into());
        cfg.hotkey_overrides.insert("Exit".into(), "bad!".into());
        assert_eq!(effective_hotkey_char(&cfg, "Panel"), 'K');
        assert_eq!(effective_hotkey_char(&cfg, "Snip"), '7');
        assert_eq!(effective_hotkey_char(&cfg, "Exit"), 'Q');
    }

    #[test]
    fn target_game_matches_expected_window_titles() {
        assert!(TargetGame::Gta5.matches_title("Grand Theft Auto V"));
        assert!(TargetGame::Gta5.matches_title("Grand Theft Auto V Enhanced"));
        assert!(!TargetGame::Gta5.matches_title("Red Dead Redemption 2"));
        assert!(TargetGame::Rdr2.matches_title("Red Dead Redemption 2"));
        assert!(TargetGame::AnyWindow.matches_title("Cyberpunk 2077"));
        assert!(!TargetGame::AnyWindow.matches_title("GTA 5 Online TR — Kontrol Paneli"));
        assert!(TargetGame::Custom("Cyberpunk".into()).matches_title("Cyberpunk 2077 (C)"));
    }
}
