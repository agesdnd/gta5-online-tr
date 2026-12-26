use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ,
};

pub const ZONE_KEYS: [&str; 5] = ["Subtitle", "TopLeft", "Feed", "Chat", "Phone"];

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub monitor_left: i32,
    pub monitor_top: i32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub target_lang: String,
    pub cover_mode: bool,
    pub cinematic_subtitles: bool,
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
    pub deepl_api_key: String,
    pub libretranslate_url: String,
    pub dub_enabled: bool,
    pub dub_mode: DubMode,
    pub piper_model: String,
    pub dub_volume: f32,
    pub audio_ducking: bool,
    pub dub_skip_objectives: bool,
    pub gta_game_dir: String,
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
            cover_mode: true,
            cinematic_subtitles: false,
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
            deepl_api_key: String::new(),
            libretranslate_url: String::new(),
            dub_enabled: false,
            dub_mode: DubMode::Local,
            piper_model: "tr_TR-fahrettin-medium".into(),
            dub_volume: 0.75,
            audio_ducking: true,
            dub_skip_objectives: false,
            gta_game_dir: detect_default_gta_dir(),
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
        if self.target_lang.trim().is_empty() {
            self.target_lang = "tr".into();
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
        cfg.clamp_to_monitor(cur_left, cur_top, cur_w, cur_h);
        cfg
    }

    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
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

pub fn backup_settings_zip(base_dir: &Path, dest_zip: &Path) -> Result<usize, String> {
    let files = [
        "altyazi_ayar.json",
        "sozluk.json",
        "telaffuz.json",
        "gta_notlar.txt",
        "sayaclar.json",
        "ceviri_onbellek.json",
    ];
    let tmp = dest_zip.with_extension("zip.tmp");
    let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;
    for name in files {
        let p = base_dir.join(name);
        if p.exists() {
            if let Ok(bytes) = fs::read(&p) {
                // Scrub API secrets before placing altyazi_ayar.json into a shareable ZIP backup
                let payload = if name == "altyazi_ayar.json" {
                    if let Ok(mut cfg) = serde_json::from_slice::<AppConfig>(&bytes) {
                        cfg.deepl_api_key.clear();
                        serde_json::to_vec_pretty(&cfg).unwrap_or(bytes)
                    } else {
                        bytes
                    }
                } else {
                    bytes
                };
                zip.start_file(name, opts).map_err(|e| e.to_string())?;
                zip.write_all(&payload).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
    }
    zip.finish().map_err(|e| e.to_string())?;
    fs::copy(&tmp, dest_zip).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&tmp);
    Ok(count)
}

#[allow(dead_code)]
pub fn restore_settings_zip(base_dir: &Path, src_zip: &Path) -> Result<usize, String> {
    let allowed = [
        "altyazi_ayar.json",
        "sozluk.json",
        "telaffuz.json",
        "gta_notlar.txt",
        "sayaclar.json",
        "ceviri_onbellek.json",
    ];
    let file = fs::File::open(src_zip).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut restored = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if allowed.contains(&name.as_str()) {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            let dst = base_dir.join(&name);
            let tmp = dst.with_extension("tmp");
            fs::write(&tmp, &buf).map_err(|e| e.to_string())?;
            fs::copy(&tmp, &dst).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&tmp);
            restored += 1;
        }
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
        // Secret API key must NEVER be exported into ZIP backups
        let restored_cfg: AppConfig =
            serde_json::from_str(&fs::read_to_string(dir.join("altyazi_ayar.json")).unwrap())
                .unwrap();
        assert!(restored_cfg.deepl_api_key.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
