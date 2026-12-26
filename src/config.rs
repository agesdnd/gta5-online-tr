use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const ZONE_KEYS: [&str; 5] = ["Subtitle", "TopLeft", "Feed", "Chat", "Phone"];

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
}

impl EngineMode {
    pub fn label(self) -> &'static str {
        match self {
            EngineMode::Auto => "Otomatik (Google → MyMemory → Ollama CPU)",
            EngineMode::OnlineOnly => "Yalnızca Çevrimiçi (Google → MyMemory)",
            EngineMode::OllamaFirst => "Yerel AI Öncelikli (Ollama CPU → Google)",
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
    pub fn label(self) -> &'static str {
        match self {
            DubMode::Local => "Windows Tolga (Dahili, 0 ms)",
            DubMode::Piper => "Piper Yerel AI (~90 ms, Opsiyonel Python)",
            DubMode::Neural => "Edge Bulut AI (Ahmet/Emel, Opsiyonel Python)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub version: u32,
    pub screen_width: i32,
    pub screen_height: i32,
    pub cover_mode: bool,
    pub only_when_gta_focus: bool,
    pub auto_exit_with_gta: bool,
    pub high_contrast_ocr: bool,
    pub upscale_small_ocr: bool,
    pub hud_box_filter: bool,
    pub font_scale: FontScale,
    pub opacity: f64,
    pub engine_mode: EngineMode,
    pub ollama_model: String,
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
        Self::default_for_screen(1920, 1080)
    }
}

impl AppConfig {
    pub fn default_for_screen(w: i32, h: i32) -> Self {
        let w = w.max(800);
        let h = h.max(600);
        let mut zones = BTreeMap::new();
        zones.insert(
            "Subtitle".into(),
            ZoneRect {
                enabled: true,
                x: (w as f64 * 0.16) as i32,
                y: (h as f64 * 0.82) as i32,
                width: (w as f64 * 0.68) as i32,
                height: (h as f64 * 0.13) as i32,
            },
        );
        zones.insert(
            "TopLeft".into(),
            ZoneRect {
                enabled: true,
                x: (w as f64 * 0.01) as i32,
                y: (h as f64 * 0.02) as i32,
                width: (w as f64 * 0.27) as i32,
                height: (h as f64 * 0.24) as i32,
            },
        );
        zones.insert(
            "Feed".into(),
            ZoneRect {
                enabled: true,
                x: (w as f64 * 0.01) as i32,
                y: (h as f64 * 0.54) as i32,
                width: (w as f64 * 0.23) as i32,
                height: (h as f64 * 0.24) as i32,
            },
        );
        zones.insert(
            "Chat".into(),
            ZoneRect {
                enabled: false,
                x: (w as f64 * 0.66) as i32,
                y: (h as f64 * 0.22) as i32,
                width: (w as f64 * 0.33) as i32,
                height: (h as f64 * 0.26) as i32,
            },
        );
        zones.insert(
            "Phone".into(),
            ZoneRect {
                enabled: true,
                x: (w as f64 * 0.77) as i32,
                y: (h as f64 * 0.50) as i32,
                width: (w as f64 * 0.21) as i32,
                height: (h as f64 * 0.43) as i32,
            },
        );

        Self {
            version: 1,
            screen_width: w,
            screen_height: h,
            cover_mode: true,
            only_when_gta_focus: true,
            auto_exit_with_gta: true,
            high_contrast_ocr: false,
            upscale_small_ocr: true,
            hud_box_filter: true,
            font_scale: FontScale::Orta,
            opacity: 0.88,
            engine_mode: EngineMode::Auto,
            ollama_model: "qwen3:8b".into(),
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

    pub fn clamp_to_screen(&mut self, cur_w: i32, cur_h: i32) {
        let cur_w = cur_w.max(800);
        let cur_h = cur_h.max(600);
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
        let changed = (sx - 1.0).abs() > 0.01 || (sy - 1.0).abs() > 0.01;

        let defaults = Self::default_for_screen(cur_w, cur_h);
        for key in ZONE_KEYS {
            let z = self
                .zones
                .entry(key.to_string())
                .or_insert_with(|| defaults.zones[key].clone());
            if changed {
                z.x = (z.x as f64 * sx).round() as i32;
                z.y = (z.y as f64 * sy).round() as i32;
                z.width = (z.width as f64 * sx).round() as i32;
                z.height = (z.height as f64 * sy).round() as i32;
            }
            z.width = z.width.clamp(80, cur_w - 10);
            z.height = z.height.clamp(25, cur_h - 10);
            z.x = z.x.clamp(0, cur_w - z.width);
            z.y = z.y.clamp(0, cur_h - z.height);
        }
        self.screen_width = cur_w;
        self.screen_height = cur_h;
        self.opacity = self.opacity.clamp(0.50, 1.0);
        self.dub_volume = self.dub_volume.clamp(0.10, 1.0);
    }

    pub fn load_or_default(path: &Path, cur_w: i32, cur_h: i32) -> Self {
        let mut cfg = if let Ok(raw) = fs::read_to_string(path) {
            serde_json::from_str::<AppConfig>(&raw)
                .unwrap_or_else(|_| Self::default_for_screen(cur_w, cur_h))
        } else {
            Self::default_for_screen(cur_w, cur_h)
        };
        cfg.clamp_to_screen(cur_w, cur_h);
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
            // Portable mode if writable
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
                zip.start_file(name, opts).map_err(|e| e.to_string())?;
                zip.write_all(&bytes).map_err(|e| e.to_string())?;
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
    fn backup_and_restore_roundtrip() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_cfg_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let cfg = AppConfig::default_for_screen(1920, 1200);
        cfg.save_atomic(&dir.join("altyazi_ayar.json")).unwrap();
        fs::write(dir.join("gta_notlar.txt"), "Cayo Perico").unwrap();

        let zpath = dir.join("backup.zip");
        let n = backup_settings_zip(&dir, &zpath).unwrap();
        assert_eq!(n, 2);

        fs::remove_file(dir.join("gta_notlar.txt")).unwrap();
        let r = restore_settings_zip(&dir, &zpath).unwrap();
        assert_eq!(r, 2);
        assert_eq!(
            fs::read_to_string(dir.join("gta_notlar.txt")).unwrap(),
            "Cayo Perico"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
