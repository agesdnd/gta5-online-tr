use crate::config::{atomic_write_text, target_lang_name, EngineMode};
use crate::gta_text::{lookup_curated_idiom, normalize_key, polish_translation};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct Translator {
    cache_path: PathBuf,
    glossary_path: PathBuf,
    cache: Mutex<BTreeMap<String, String>>,
    glossary: Mutex<BTreeMap<String, String>>,
    google_cooldown_until: Mutex<Option<Instant>>,
    ollama_offline_until: Mutex<Option<Instant>>,
    pub ollama_model: Mutex<String>,
    pub ollama_threads: usize,
    pub last_provider: Mutex<String>,
    pub last_error: Mutex<String>,
    dirty_count: Mutex<usize>,
}

impl Translator {
    pub fn new(base_dir: &Path, ollama_model: &str) -> Self {
        let cache_path = base_dir.join("ceviri_onbellek.json");
        let glossary_path = base_dir.join("sozluk.json");

        let cache = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|s| serde_json::from_str::<BTreeMap<String, String>>(&s).ok())
            .unwrap_or_default();

        let glossary = load_glossary_file(&glossary_path);
        let cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8);
        let threads = (cpus / 4).clamp(2, 4);

        let tr = Self {
            cache_path,
            glossary_path,
            cache: Mutex::new(cache),
            glossary: Mutex::new(glossary),
            google_cooldown_until: Mutex::new(None),
            ollama_offline_until: Mutex::new(None),
            ollama_model: Mutex::new(ollama_model.to_string()),
            ollama_threads: threads,
            last_provider: Mutex::new("Henüz çeviri yapılmadı".into()),
            last_error: Mutex::new("Yok".into()),
            dirty_count: Mutex::new(0),
        };
        tr.probe_ollama();
        tr
    }

    pub fn glossary_count(&self) -> usize {
        self.glossary.lock().map(|g| g.len()).unwrap_or(0)
    }

    pub fn cache_count(&self) -> usize {
        self.cache.lock().map(|c| c.len()).unwrap_or(0)
    }

    pub fn reload_glossary(&self) -> usize {
        let g = load_glossary_file(&self.glossary_path);
        let len = g.len();
        if let Ok(mut guard) = self.glossary.lock() {
            *guard = g;
        }
        len
    }

    #[allow(dead_code)]
    pub fn add_glossary_entry(&self, en: &str, tr: &str) -> Result<usize, String> {
        let en = en.trim();
        let tr = tr.trim();
        if en.is_empty() || tr.is_empty() {
            return Err("İngilizce ve Türkçe alanları boş olamaz.".into());
        }
        let mut guard = self.glossary.lock().map_err(|_| "Kilit hatası")?;
        guard.insert(en.to_string(), tr.to_string());
        let json = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
        atomic_write_text(&self.glossary_path, &json)?;
        Ok(guard.len())
    }

    pub fn save_cache_now(&self) {
        if let Ok(guard) = self.cache.lock() {
            if let Ok(json) = serde_json::to_string_pretty(&*guard) {
                let _ = atomic_write_text(&self.cache_path, &json);
            }
        }
        if let Ok(mut d) = self.dirty_count.lock() {
            *d = 0;
        }
    }

    pub fn is_ollama_likely_online(&self) -> bool {
        self.ollama_offline_until
            .lock()
            .ok()
            .and_then(|g| *g)
            .map(|until| Instant::now() >= until)
            .unwrap_or(true)
    }

    pub fn probe_ollama(&self) -> Option<String> {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(450))
            .build();
        let resp = match agent.get("http://127.0.0.1:11434/api/tags").call() {
            Ok(r) => r,
            Err(_) => {
                if let Ok(mut u) = self.ollama_offline_until.lock() {
                    *u = Some(Instant::now() + Duration::from_secs(30));
                }
                return None;
            }
        };
        let val: Value = resp.into_json().ok()?;
        let models = val.get("models")?.as_array()?;
        let names: Vec<String> = models
            .iter()
            .filter_map(|m| {
                m.get("name")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string())
            })
            .collect();
        if names.is_empty() {
            return None;
        }
        if let Ok(mut u) = self.ollama_offline_until.lock() {
            *u = None;
        }
        let preferred = self
            .ollama_model
            .lock()
            .map(|m| m.clone())
            .unwrap_or_default();
        let chosen = if names.iter().any(|n| n == &preferred) {
            preferred
        } else {
            names[0].clone()
        };
        if let Ok(mut m) = self.ollama_model.lock() {
            *m = chosen.clone();
        }
        Some(chosen)
    }

    #[allow(dead_code)]
    pub fn translate_en_to_tr(&self, text: &str, mode: EngineMode) -> Option<String> {
        self.translate_en_to_target(text, "tr", mode)
    }

    /// Translates game text (en -> target_lang) using Idioms (tr) -> Namespaced Disk Cache -> Network -> Polish (tr).
    pub fn translate_en_to_target(
        &self,
        text: &str,
        target_lang: &str,
        mode: EngineMode,
    ) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let tl = if target_lang.trim().is_empty() {
            "tr"
        } else {
            target_lang.trim()
        };
        if tl.eq_ignore_ascii_case("en") {
            return Some(trimmed.to_string());
        }
        if tl.eq_ignore_ascii_case("tr") {
            if let Some(idiom) = lookup_curated_idiom(trimmed) {
                if let Ok(mut p) = self.last_provider.lock() {
                    *p = "GTA Deyim Sözlüğü (0 ms)".into();
                }
                return Some(idiom);
            }
        }

        let norm = normalize_key(trimmed);
        let cache_key = if norm.is_empty() {
            String::new()
        } else {
            format!("{tl}:{norm}")
        };

        if !cache_key.is_empty() {
            if let Ok(c) = self.cache.lock() {
                if let Some(hit) = c.get(&cache_key) {
                    if let Ok(mut p) = self.last_provider.lock() {
                        *p = "Yerel Önbellek (0 ms)".into();
                    }
                    return Some(hit.clone());
                }
            }
        }

        let raw_tr = self.translate_network(trimmed, "en", tl, mode, false)?;
        let polished = if tl.eq_ignore_ascii_case("tr") {
            let glossary_snap = self.glossary.lock().map(|g| g.clone()).unwrap_or_default();
            polish_translation(trimmed, &raw_tr, &glossary_snap)
        } else {
            raw_tr.trim().to_string()
        };
        if polished.is_empty() {
            return None;
        }

        if !cache_key.is_empty() {
            let should_flush = {
                if let Ok(mut c) = self.cache.lock() {
                    if c.len() >= 2500 {
                        if let Some(first_key) = c.keys().next().cloned() {
                            c.remove(&first_key);
                        }
                    }
                    c.insert(cache_key, polished.clone());
                }
                if let Ok(mut d) = self.dirty_count.lock() {
                    *d += 1;
                    *d >= 5
                } else {
                    false
                }
            };
            if should_flush {
                self.save_cache_now();
            }
        }
        Some(polished)
    }

    #[allow(dead_code)]
    pub fn translate_tr_to_en(&self, text: &str, prefer_ollama: bool) -> Option<String> {
        self.translate_chat_to_en(text, "tr", prefer_ollama)
    }

    /// Translates player chat (source_lang -> en) for Quick Chat.
    pub fn translate_chat_to_en(
        &self,
        text: &str,
        source_lang: &str,
        prefer_ollama: bool,
    ) -> Option<String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let sl = if source_lang.trim().is_empty() {
            "tr"
        } else {
            source_lang.trim()
        };
        if sl.eq_ignore_ascii_case("en") {
            return Some(trimmed.to_string());
        }
        let mode = if prefer_ollama && self.is_ollama_likely_online() {
            EngineMode::OllamaFirst
        } else {
            EngineMode::Auto
        };
        self.translate_network(trimmed, sl, "en", mode, true)
    }

    fn translate_network(
        &self,
        text: &str,
        sl: &str,
        tl: &str,
        mode: EngineMode,
        gaming_chat: bool,
    ) -> Option<String> {
        match mode {
            EngineMode::OllamaFirst => self
                .via_ollama(text, sl, tl, gaming_chat)
                .or_else(|| self.via_google(text, sl, tl))
                .or_else(|| self.via_mymemory(text, sl, tl)),
            EngineMode::OnlineOnly => self
                .via_google(text, sl, tl)
                .or_else(|| self.via_mymemory(text, sl, tl)),
            EngineMode::Auto => self
                .via_google(text, sl, tl)
                .or_else(|| self.via_mymemory(text, sl, tl))
                .or_else(|| self.via_ollama(text, sl, tl, gaming_chat)),
        }
    }

    fn via_google(&self, text: &str, sl: &str, tl: &str) -> Option<String> {
        if let Ok(g) = self.google_cooldown_until.lock() {
            if let Some(until) = *g {
                if Instant::now() < until {
                    return None;
                }
            }
        }
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(2600))
            .build();
        let resp = match agent
            .get("https://translate.googleapis.com/translate_a/single")
            .query("client", "gtx")
            .query("sl", sl)
            .query("tl", tl)
            .query("dt", "t")
            .query("q", text)
            .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(429, _)) => {
                if let Ok(mut g) = self.google_cooldown_until.lock() {
                    *g = Some(Instant::now() + Duration::from_secs(20));
                }
                if let Ok(mut e) = self.last_error.lock() {
                    *e = "Google HTTP 429 (20 sn bekleme)".into();
                }
                return None;
            }
            Err(err) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("Google: {err}");
                }
                return None;
            }
        };

        let val: Value = resp.into_json().ok()?;
        let segs = val.get(0)?.as_array()?;
        let mut out = String::new();
        for seg in segs {
            if let Some(piece) = seg.get(0).and_then(|v| v.as_str()) {
                out.push_str(piece);
            }
        }
        let res = out.trim().to_string();
        if res.is_empty() {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = "Google Translate".into();
        }
        Some(res)
    }

    fn via_mymemory(&self, text: &str, sl: &str, tl: &str) -> Option<String> {
        if text.len() > 450 {
            return None;
        }
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(2800))
            .build();
        let pair = format!("{sl}|{tl}");
        let resp = match agent
            .get("https://api.mymemory.translated.net/get")
            .query("q", text)
            .query("langpair", &pair)
            .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        {
            Ok(r) => r,
            Err(err) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("MyMemory: {err}");
                }
                return None;
            }
        };
        let val: Value = resp.into_json().ok()?;
        let raw = val.get("responseData")?.get("translatedText")?.as_str()?;
        let res = html_unescape_basic(raw).trim().to_string();
        let upper = res.to_uppercase();
        let bad = res.len() < 2
            || res.len() > (text.len() * 3).max(80)
            || upper.contains("MYMEMORY WARNING")
            || upper.contains("QUERY LENGTH LIMIT")
            || upper.contains("PLEASE SELECT TWO")
            || upper.contains("INVALID");
        if bad {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = "MyMemory (Yedek)".into();
        }
        Some(res)
    }

    fn via_ollama(&self, text: &str, sl: &str, tl: &str, gaming_chat: bool) -> Option<String> {
        if !self.is_ollama_likely_online() {
            return None;
        }
        let model = self
            .ollama_model
            .lock()
            .map(|m| m.clone())
            .unwrap_or_else(|_| "qwen3:8b".into());
        let sl_name = target_lang_name(sl);
        let tl_name = target_lang_name(tl);
        let prompt = if tl == "en" {
            if gaming_chat {
                format!("Translate this {sl_name} GTA Online player chat message into short, natural casual English gaming chat. Output ONLY the English message, no quotes, no explanation:\n{text}")
            } else {
                format!("Translate from {sl_name} to English. Output ONLY the translation, no quotes, no explanation:\n{text}")
            }
        } else {
            format!("Translate this GTA Online game text from English to short, natural {tl_name}. Keep GTA proper names (Los Santos, Davis, Kosatka, Cayo Perico, Lester, Pavel, Oppressor) intact. Output ONLY the {tl_name} translation, no quotes, no explanation:\n{text}")
        };

        let payload = serde_json::json!({
            "model": model,
            "prompt": prompt,
            "stream": false,
            "think": false,
            "keep_alive": "2m",
            "options": {
                "num_gpu": 0,
                "num_thread": self.ollama_threads,
                "num_ctx": 512,
                "num_predict": 140,
                "temperature": if gaming_chat { 0.25 } else { 0.1 }
            }
        });

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(12))
            .build();
        let resp = match agent
            .post("http://127.0.0.1:11434/api/generate")
            .send_json(payload)
        {
            Ok(r) => r,
            Err(err) => {
                if let Ok(mut u) = self.ollama_offline_until.lock() {
                    *u = Some(Instant::now() + Duration::from_secs(30));
                }
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("Ollama: {err}");
                }
                return None;
            }
        };

        let val: Value = resp.into_json().ok()?;
        let raw = val.get("response")?.as_str()?;
        let re_think = Regex::new(r"(?is)<think>.*?</think>").ok()?;
        let cleaned = re_think.replace_all(raw, "").trim().to_string();
        let re_prefix = Regex::new(r"(?i)^(Çeviri|Translation|Türkçe)\s*:\s*").ok()?;
        let cleaned = re_prefix
            .replace(&cleaned, "")
            .trim()
            .trim_matches(['"', '\''])
            .to_string();
        if cleaned.is_empty() || cleaned.len() > (text.len() * 3).max(95) {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = format!("Ollama ({model} CPU)");
        }
        Some(cleaned)
    }
}

fn html_unescape_basic(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn load_glossary_file(path: &Path) -> BTreeMap<String, String> {
    if !path.exists() {
        let mut defaults = BTreeMap::new();
        for (k, v) in [
            ("Griefer", "Griefer"),
            ("Tryhard", "Tryhard"),
            ("Nightclub", "Gece Kulübü"),
            ("Bunker", "Sığınak"),
            ("Arcade", "Atari Salonu"),
            ("Agency", "Ajans"),
            ("Auto Shop", "Tamirhane"),
            ("Salvage Yard", "Hurdalık"),
            ("Bail Office", "Kefalet Bürosu"),
            ("Garment Factory", "Konfeksiyon Fabrikası"),
            ("Sell Mission", "Satış Görevi"),
        ] {
            defaults.insert(k.to_string(), v.to_string());
        }
        if let Ok(json) = serde_json::to_string_pretty(&defaults) {
            let _ = atomic_write_text(path, &json);
        }
        return defaults;
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<BTreeMap<String, String>>(&s).ok())
        .unwrap_or_default()
}
