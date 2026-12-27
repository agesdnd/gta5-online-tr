use crate::config::{atomic_write_text, target_lang_name, EngineMode};
use crate::gta_text::{
    lookup_curated_idiom, mask_online_player_names, normalize_key, polish_translation,
};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub type ProbeResult = (&'static str, Result<(u64, String), String>);

#[derive(Debug, Clone, Copy, Default)]
pub struct MetricsSnapshot {
    pub total_requests: u64,
    pub idiom_hits: u64,
    pub cache_hits: u64,
    pub network_calls: u64,
    pub network_failures: u64,
    pub last_translate_ms: u64,
    pub avg_network_ms: u64,
    pub cache_hit_pct: u64,
}

#[derive(Debug, Clone)]
pub struct TranslateRequest<'a> {
    pub text: &'a str,
    pub source_lang: &'a str,
    pub target_lang: &'a str,
    pub zone_key: &'a str,
    pub mode: EngineMode,
    pub mask_player_names: bool,
    pub deepl_api_key: &'a str,
    pub libretranslate_url: &'a str,
    pub llm_api_url: &'a str,
    pub llm_api_key: &'a str,
    pub llm_model: &'a str,
    pub llm_system_prompt: &'a str,
}

fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into()
}

/// Normalizes an OpenAI-compatible chat completions endpoint (Groq, Gemini OpenAI, OpenRouter, DeepSeek, ChatGPT, LM Studio).
pub fn normalize_openai_compat_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }
    if lower.ends_with("/chat/completions") {
        Some(trimmed.to_string())
    } else if lower.ends_with("/v1") || lower.ends_with("/v1beta/openai") {
        Some(format!("{trimmed}/chat/completions"))
    } else {
        Some(format!("{trimmed}/v1/chat/completions"))
    }
}

/// Selects official DeepL Free (`:fx` key suffix) vs Pro endpoint.
pub fn deepl_endpoint_for_key(api_key: &str) -> &'static str {
    if api_key.trim().ends_with(":fx") {
        "https://api-free.deepl.com/v2/translate"
    } else {
        "https://api.deepl.com/v2/translate"
    }
}

/// Normalizes a user-provided LibreTranslate base URL (`http://` or `https://`) to its `/translate` endpoint.
pub fn normalize_libretranslate_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return None;
    }
    if lower.ends_with("/translate") {
        Some(trimmed.to_string())
    } else {
        Some(format!("{trimmed}/translate"))
    }
}

fn deepl_lang_code(code: &str, is_target: bool) -> String {
    match code.trim().to_lowercase().as_str() {
        "en" => {
            if is_target {
                "EN-US".into()
            } else {
                "EN".into()
            }
        }
        "pt" => {
            if is_target {
                "PT-PT".into()
            } else {
                "PT".into()
            }
        }
        other => other.to_uppercase(),
    }
}

pub struct Translator {
    cache_path: PathBuf,
    glossary_path: PathBuf,
    cache: Mutex<BTreeMap<String, String>>,
    glossary: Mutex<BTreeMap<String, String>>,
    recent_context: Mutex<VecDeque<String>>,
    google_cooldown_until: Mutex<Option<Instant>>,
    ollama_offline_until: Mutex<Option<Instant>>,
    pub ollama_model: Mutex<String>,
    pub ollama_threads: usize,
    pub last_provider: Mutex<String>,
    pub last_error: Mutex<String>,
    dirty_count: Mutex<usize>,
    total_requests: AtomicU64,
    idiom_hits: AtomicU64,
    cache_hits: AtomicU64,
    network_calls: AtomicU64,
    network_failures: AtomicU64,
    last_translate_ms: AtomicU64,
    total_network_ms: AtomicU64,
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
            recent_context: Mutex::new(VecDeque::with_capacity(4)),
            google_cooldown_until: Mutex::new(None),
            ollama_offline_until: Mutex::new(None),
            ollama_model: Mutex::new(ollama_model.to_string()),
            ollama_threads: threads,
            last_provider: Mutex::new("Henüz çeviri yapılmadı".into()),
            last_error: Mutex::new("Yok".into()),
            dirty_count: Mutex::new(0),
            total_requests: AtomicU64::new(0),
            idiom_hits: AtomicU64::new(0),
            cache_hits: AtomicU64::new(0),
            network_calls: AtomicU64::new(0),
            network_failures: AtomicU64::new(0),
            last_translate_ms: AtomicU64::new(0),
            total_network_ms: AtomicU64::new(0),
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

    pub fn remove_glossary_entry(&self, en: &str) -> Result<bool, String> {
        let en = en.trim();
        if en.is_empty() {
            return Ok(false);
        }
        let mut guard = self.glossary.lock().map_err(|_| "Kilit hatası")?;
        let key = guard.keys().find(|k| k.eq_ignore_ascii_case(en)).cloned();
        if let Some(k) = key {
            guard.remove(&k);
            let json = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
            atomic_write_text(&self.glossary_path, &json)?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn list_glossary_entries(&self) -> Vec<(String, String)> {
        self.glossary
            .lock()
            .map(|g| g.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default()
    }

    /// Returns up to 12 matching glossary terms (case-insensitive whole-word match) formatted
    /// as `"Key → Value; ..."` to enforce consistent terminology in LLM prompts.
    pub fn glossary_hints(&self, text: &str) -> String {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let Ok(guard) = self.glossary.lock() else {
            return String::new();
        };
        let mut matches: Vec<String> = Vec::new();
        for (k, v) in guard.iter() {
            if matches.len() >= 12 {
                break;
            }
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty() || vt.is_empty() {
                continue;
            }
            if let Ok(re) = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(kt))) {
                if re.is_match(trimmed) {
                    matches.push(format!("{kt} → {vt}"));
                }
            }
        }
        matches.join("; ")
    }

    /// Exports the user's custom glossary (`sozluk.json`) to a shareable JSON file.
    pub fn export_glossary_to(&self, dest: &Path) -> Result<usize, String> {
        let guard = self.glossary.lock().map_err(|_| "Kilit hatası")?;
        let json = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
        atomic_write_text(dest, &json)?;
        Ok(guard.len())
    }

    /// Imports and merges a community JSON dictionary (`{"English": "Translation"}`) without erasing existing entries.
    /// Returns `(newly_added_or_updated_count, total_count)`.
    pub fn import_merge_glossary_from(&self, src: &Path) -> Result<(usize, usize), String> {
        let raw = fs::read_to_string(src).map_err(|e| format!("Dosya okunamadı: {e}"))?;
        let incoming: BTreeMap<String, String> =
            serde_json::from_str(&raw).map_err(|e| format!("Geçersiz sözlük JSON biçimi: {e}"))?;
        let mut guard = self.glossary.lock().map_err(|_| "Kilit hatası")?;
        let mut added = 0usize;
        for (k, v) in incoming {
            let kt = k.trim();
            let vt = v.trim();
            if kt.is_empty() || vt.is_empty() {
                continue;
            }
            if !guard.contains_key(kt) {
                guard.insert(kt.to_string(), vt.to_string());
                added += 1;
            }
        }
        let json = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
        atomic_write_text(&self.glossary_path, &json)?;
        Ok((added, guard.len()))
    }

    /// Pins a user-corrected translation into the persistent disk cache so it is always reused (0 ms).
    pub fn pin_cache_override(
        &self,
        source_en: &str,
        target_lang: &str,
        corrected: &str,
    ) -> Result<(), String> {
        let norm = normalize_key(source_en);
        let fixed = corrected.trim();
        if norm.is_empty() || fixed.is_empty() {
            return Err("Kaynak metin ve düzeltilmiş çeviri boş olamaz.".into());
        }
        let tl = if target_lang.trim().is_empty() {
            "tr"
        } else {
            target_lang.trim()
        };
        let key = format!("{tl}:{norm}");
        if let Ok(mut c) = self.cache.lock() {
            c.insert(key, fixed.to_string());
        }
        self.save_cache_now();
        Ok(())
    }

    pub fn record_context(&self, line: &str) {
        let trimmed = line.trim();
        if trimmed.len() < 4 {
            return;
        }
        if let Ok(mut q) = self.recent_context.lock() {
            if q.back().map(|s| s == trimmed).unwrap_or(false) {
                return;
            }
            q.push_back(trimmed.to_string());
            while q.len() > 3 {
                q.pop_front();
            }
        }
    }

    pub fn context_snapshot(&self) -> String {
        self.recent_context
            .lock()
            .map(|q| q.iter().cloned().collect::<Vec<_>>().join(" | "))
            .unwrap_or_default()
    }

    pub fn metrics_snapshot(&self) -> MetricsSnapshot {
        let total = self.total_requests.load(Ordering::Relaxed);
        let idioms = self.idiom_hits.load(Ordering::Relaxed);
        let cache = self.cache_hits.load(Ordering::Relaxed);
        let net = self.network_calls.load(Ordering::Relaxed);
        let fails = self.network_failures.load(Ordering::Relaxed);
        let last_ms = self.last_translate_ms.load(Ordering::Relaxed);
        let total_net_ms = self.total_network_ms.load(Ordering::Relaxed);
        let avg_network_ms = total_net_ms.checked_div(net).unwrap_or(0);
        let cache_hit_pct = ((idioms + cache) * 100).checked_div(total).unwrap_or(0);
        MetricsSnapshot {
            total_requests: total,
            idiom_hits: idioms,
            cache_hits: cache,
            network_calls: net,
            network_failures: fails,
            last_translate_ms: last_ms,
            avg_network_ms,
            cache_hit_pct,
        }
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
        let agent = http_agent(Duration::from_millis(450));
        let mut resp = match agent.get("http://127.0.0.1:11434/api/tags").call() {
            Ok(r) => r,
            Err(_) => {
                if let Ok(mut u) = self.ollama_offline_until.lock() {
                    *u = Some(Instant::now() + Duration::from_secs(30));
                }
                return None;
            }
        };
        let val: Value = resp.body_mut().read_json().ok()?;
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

    /// Probes Google, MyMemory, and local Ollama directly (bypassing cache) for `--selftest-net`.
    pub fn probe_backends(&self) -> Vec<ProbeResult> {
        type ProbeFn = fn(&Translator, &str) -> Option<String>;
        let sample = "Get in the car.";
        let mut results = Vec::with_capacity(3);

        let probes: [(&'static str, ProbeFn); 3] = [
            ("Google", |s, t| s.via_google(t, "en", "tr")),
            ("MyMemory", |s, t| s.via_mymemory(t, "en", "tr")),
            ("Ollama", |s, t| s.via_ollama(t, "en", "tr", false, "")),
        ];
        for (name, f) in probes {
            if let Ok(mut e) = self.last_error.lock() {
                *e = "Yok".into();
            }
            let t0 = Instant::now();
            let out = f(self, sample);
            let ms = t0.elapsed().as_millis() as u64;
            match out {
                Some(tr) => results.push((name, Ok((ms, tr)))),
                None => {
                    let err = self
                        .last_error
                        .lock()
                        .map(|e| e.clone())
                        .unwrap_or_else(|_| "bilinmeyen hata".into());
                    results.push((name, Err(err)));
                }
            }
        }
        results
    }

    #[allow(dead_code)]
    pub fn translate_en_to_tr(&self, text: &str, mode: EngineMode) -> Option<String> {
        self.translate_en_to_target(text, "tr", mode)
    }

    #[allow(dead_code)]
    pub fn translate_en_to_target(
        &self,
        text: &str,
        target_lang: &str,
        mode: EngineMode,
    ) -> Option<String> {
        self.translate_en_to_target_ex(&TranslateRequest {
            text,
            source_lang: "en",
            target_lang,
            zone_key: "Subtitle",
            mode,
            mask_player_names: false,
            deepl_api_key: "",
            libretranslate_url: "",
            llm_api_url: "",
            llm_api_key: "",
            llm_model: "",
            llm_system_prompt: "",
        })
    }

    /// Translates game text (`source_lang` -> `target_lang`) using Optional Player Masking -> Idioms (en->tr) ->
    /// Namespaced Disk Cache -> Network (respecting Privacy Mode) -> Polish (en->tr).
    pub fn translate_en_to_target_ex(&self, req: &TranslateRequest<'_>) -> Option<String> {
        let trimmed_raw = req.text.trim();
        if trimmed_raw.is_empty() {
            return None;
        }
        let prepared = if req.mask_player_names {
            mask_online_player_names(trimmed_raw, req.zone_key)
        } else {
            trimmed_raw.to_string()
        };
        let trimmed = prepared.trim();
        if trimmed.is_empty() {
            return None;
        }
        let sl = if req.source_lang.trim().is_empty() {
            "en"
        } else {
            req.source_lang.trim()
        };
        let tl = if req.target_lang.trim().is_empty() {
            "tr"
        } else {
            req.target_lang.trim()
        };
        if sl.eq_ignore_ascii_case(tl) {
            return Some(trimmed.to_string());
        }
        self.total_requests.fetch_add(1, Ordering::Relaxed);
        if sl.eq_ignore_ascii_case("en") && tl.eq_ignore_ascii_case("tr") {
            if let Some(idiom) = lookup_curated_idiom(trimmed) {
                self.idiom_hits.fetch_add(1, Ordering::Relaxed);
                self.last_translate_ms.store(0, Ordering::Relaxed);
                if req.zone_key == "Subtitle" {
                    self.record_context(trimmed);
                }
                if let Ok(mut p) = self.last_provider.lock() {
                    *p = "GTA Deyim Sözlüğü (0 ms)".into();
                }
                return Some(idiom);
            }
        }

        let norm = normalize_key(trimmed);
        let cache_key = if norm.is_empty() {
            String::new()
        } else if sl.eq_ignore_ascii_case("en") {
            format!("{tl}:{norm}")
        } else {
            format!("{sl}>{tl}:{norm}")
        };

        if !cache_key.is_empty() {
            if let Ok(c) = self.cache.lock() {
                if let Some(hit) = c.get(&cache_key) {
                    self.cache_hits.fetch_add(1, Ordering::Relaxed);
                    self.last_translate_ms.store(0, Ordering::Relaxed);
                    if req.zone_key == "Subtitle" {
                        self.record_context(trimmed);
                    }
                    if let Ok(mut p) = self.last_provider.lock() {
                        *p = "Yerel Önbellek (0 ms)".into();
                    }
                    return Some(hit.clone());
                }
            }
        }

        let ctx_str = if req.zone_key == "Subtitle" {
            self.context_snapshot()
        } else {
            String::new()
        };
        let t0 = Instant::now();
        let raw_opt = self.translate_network(
            trimmed,
            sl,
            tl,
            req.mode,
            false,
            req.deepl_api_key,
            req.libretranslate_url,
            req.llm_api_url,
            req.llm_api_key,
            req.llm_model,
            req.llm_system_prompt,
            &ctx_str,
        );
        let elapsed_ms = t0.elapsed().as_millis() as u64;
        let Some(raw_tr) = raw_opt else {
            self.network_failures.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if req.zone_key == "Subtitle" {
            self.record_context(trimmed);
        }
        self.network_calls.fetch_add(1, Ordering::Relaxed);
        self.last_translate_ms.store(elapsed_ms, Ordering::Relaxed);
        self.total_network_ms
            .fetch_add(elapsed_ms, Ordering::Relaxed);
        let polished = if sl.eq_ignore_ascii_case("en") && tl.eq_ignore_ascii_case("tr") {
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
    #[allow(dead_code)]
    pub fn translate_chat_to_en(
        &self,
        text: &str,
        source_lang: &str,
        prefer_ollama: bool,
    ) -> Option<String> {
        let mode = if prefer_ollama && self.is_ollama_likely_online() {
            EngineMode::OllamaFirst
        } else {
            EngineMode::Auto
        };
        self.translate_chat_to_en_ex(text, source_lang, mode, "", "")
    }

    /// Translates player chat (source_lang -> en) while honoring Privacy Mode and official backends.
    pub fn translate_chat_to_en_ex(
        &self,
        text: &str,
        source_lang: &str,
        mode: EngineMode,
        deepl_api_key: &str,
        libretranslate_url: &str,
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
        let effective_mode = match mode {
            EngineMode::OllamaOnly => EngineMode::OllamaOnly,
            EngineMode::OnlineOnly => EngineMode::OnlineOnly,
            EngineMode::OllamaFirst | EngineMode::Auto => {
                if self.is_ollama_likely_online() {
                    EngineMode::OllamaFirst
                } else {
                    EngineMode::Auto
                }
            }
        };
        self.translate_network(
            trimmed,
            sl,
            "en",
            effective_mode,
            true,
            deepl_api_key,
            libretranslate_url,
            "",
            "",
            "",
            "",
            "",
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn translate_network(
        &self,
        text: &str,
        sl: &str,
        tl: &str,
        mode: EngineMode,
        gaming_chat: bool,
        deepl_api_key: &str,
        libretranslate_url: &str,
        llm_api_url: &str,
        llm_api_key: &str,
        llm_model: &str,
        llm_system_prompt: &str,
        context: &str,
    ) -> Option<String> {
        match mode {
            // Privacy Mode: strictly local Ollama (127.0.0.1:11434) — ZERO external cloud calls.
            EngineMode::OllamaOnly => self.via_ollama(text, sl, tl, gaming_chat, context),
            EngineMode::OllamaFirst => self
                .via_ollama(text, sl, tl, gaming_chat, context)
                .or_else(|| {
                    self.via_openai_compat(
                        text,
                        sl,
                        tl,
                        llm_api_url,
                        llm_api_key,
                        llm_model,
                        llm_system_prompt,
                        context,
                    )
                })
                .or_else(|| self.via_deepl(text, sl, tl, deepl_api_key, context))
                .or_else(|| self.via_libretranslate(text, sl, tl, libretranslate_url))
                .or_else(|| self.via_google(text, sl, tl))
                .or_else(|| self.via_mymemory(text, sl, tl)),
            EngineMode::OnlineOnly => self
                .via_openai_compat(
                    text,
                    sl,
                    tl,
                    llm_api_url,
                    llm_api_key,
                    llm_model,
                    llm_system_prompt,
                    context,
                )
                .or_else(|| self.via_deepl(text, sl, tl, deepl_api_key, context))
                .or_else(|| self.via_libretranslate(text, sl, tl, libretranslate_url))
                .or_else(|| self.via_google(text, sl, tl))
                .or_else(|| self.via_mymemory(text, sl, tl)),
            EngineMode::Auto => self
                .via_openai_compat(
                    text,
                    sl,
                    tl,
                    llm_api_url,
                    llm_api_key,
                    llm_model,
                    llm_system_prompt,
                    context,
                )
                .or_else(|| self.via_deepl(text, sl, tl, deepl_api_key, context))
                .or_else(|| self.via_libretranslate(text, sl, tl, libretranslate_url))
                .or_else(|| self.via_google(text, sl, tl))
                .or_else(|| self.via_mymemory(text, sl, tl))
                .or_else(|| self.via_ollama(text, sl, tl, gaming_chat, context)),
        }
    }

    /// Universal OpenAI-compatible Chat Completions backend (Groq, Gemini OpenAI endpoint, OpenRouter, DeepSeek, ChatGPT, LM Studio).
    #[allow(clippy::too_many_arguments)]
    fn via_openai_compat(
        &self,
        text: &str,
        sl: &str,
        tl: &str,
        api_url: &str,
        api_key: &str,
        model: &str,
        custom_prompt: &str,
        context: &str,
    ) -> Option<String> {
        let endpoint = normalize_openai_compat_url(api_url)?;
        let model_name = model.trim();
        if model_name.is_empty() {
            return None;
        }
        let tl_name = target_lang_name(tl);
        let hints = self.glossary_hints(text);
        let mut sys_msg = if !custom_prompt.trim().is_empty() {
            custom_prompt.trim().to_string()
        } else {
            format!(
                "You are a concise, natural real-time video game subtitle translator. Translate from '{sl}' to natural gaming {tl_name}. Keep character and location proper names intact. Output ONLY the translation without quotes or commentary."
            )
        };
        if !hints.is_empty() {
            sys_msg.push_str(&format!(" Always use these fixed translations: {hints}."));
        }
        let user_msg = if context.trim().is_empty() {
            text.to_string()
        } else {
            format!("Previous lines for context only (do not translate): {context}\n\nTranslate this line:\n{text}")
        };
        let payload = serde_json::json!({
            "model": model_name,
            "temperature": 0.15,
            "max_tokens": 180,
            "messages": [
                { "role": "system", "content": sys_msg },
                { "role": "user", "content": user_msg }
            ]
        });
        let agent = http_agent(Duration::from_millis(5500));
        let mut req = agent.post(&endpoint);
        let key = api_key.trim();
        if !key.is_empty() {
            req = req.header("Authorization", &format!("Bearer {key}"));
        }
        let mut resp = match req.send_json(payload) {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(code)) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("LLM HTTP {code}");
                }
                return None;
            }
            Err(_) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = "LLM bağlantı hatası".into();
                }
                return None;
            }
        };
        let val: Value = resp.body_mut().read_json().ok()?;
        let raw = val
            .get("choices")?
            .as_array()?
            .first()?
            .get("message")?
            .get("content")?
            .as_str()?;
        let re_think = Regex::new(r"(?is)<think>.*?</think>").ok()?;
        let cleaned = re_think
            .replace_all(raw, "")
            .trim()
            .trim_matches(['"', '\''])
            .to_string();
        if cleaned.is_empty() {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = format!("LLM ({model_name})");
        }
        Some(cleaned)
    }

    fn via_deepl(
        &self,
        text: &str,
        sl: &str,
        tl: &str,
        api_key: &str,
        context: &str,
    ) -> Option<String> {
        let key = api_key.trim();
        if key.is_empty() {
            return None;
        }
        let endpoint = deepl_endpoint_for_key(key);
        let mut payload = serde_json::json!({
            "text": [text],
            "source_lang": deepl_lang_code(sl, false),
            "target_lang": deepl_lang_code(tl, true)
        });
        if !context.trim().is_empty() {
            if let Some(obj) = payload.as_object_mut() {
                obj.insert("context".into(), Value::String(context.to_string()));
            }
        }
        let agent = http_agent(Duration::from_millis(3200));
        let auth = format!("DeepL-Auth-Key {key}");
        let mut resp = match agent
            .post(endpoint)
            .header("Authorization", &auth)
            .send_json(payload)
        {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(code)) => {
                // Never log or expose the API key in error strings
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("DeepL HTTP {code}");
                }
                return None;
            }
            Err(_) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = "DeepL bağlantı hatası".into();
                }
                return None;
            }
        };
        let val: Value = resp.body_mut().read_json().ok()?;
        let out = val
            .get("translations")?
            .as_array()?
            .first()?
            .get("text")?
            .as_str()?
            .trim()
            .to_string();
        if out.is_empty() {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = "DeepL API (Resmi)".into();
        }
        Some(out)
    }

    fn via_libretranslate(&self, text: &str, sl: &str, tl: &str, base_url: &str) -> Option<String> {
        let endpoint = normalize_libretranslate_url(base_url)?;
        let payload = serde_json::json!({
            "q": text,
            "source": sl,
            "target": tl,
            "format": "text"
        });
        let agent = http_agent(Duration::from_millis(3200));
        let mut resp = match agent.post(&endpoint).send_json(payload) {
            Ok(r) => r,
            Err(err) => {
                if let Ok(mut e) = self.last_error.lock() {
                    *e = format!("LibreTranslate: {err}");
                }
                return None;
            }
        };
        let val: Value = resp.body_mut().read_json().ok()?;
        let out = val.get("translatedText")?.as_str()?.trim().to_string();
        if out.is_empty() {
            return None;
        }
        if let Ok(mut p) = self.last_provider.lock() {
            *p = "LibreTranslate (Özel Sunucu)".into();
        }
        Some(out)
    }

    fn via_google(&self, text: &str, sl: &str, tl: &str) -> Option<String> {
        if let Ok(g) = self.google_cooldown_until.lock() {
            if let Some(until) = *g {
                if Instant::now() < until {
                    return None;
                }
            }
        }
        let agent = http_agent(Duration::from_millis(2600));
        let mut resp = match agent
            .get("https://translate.googleapis.com/translate_a/single")
            .query("client", "gtx")
            .query("sl", sl)
            .query("tl", tl)
            .query("dt", "t")
            .query("q", text)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(429)) => {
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

        let val: Value = resp.body_mut().read_json().ok()?;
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
        let agent = http_agent(Duration::from_millis(2800));
        let pair = format!("{sl}|{tl}");
        let mut resp = match agent
            .get("https://api.mymemory.translated.net/get")
            .query("q", text)
            .query("langpair", &pair)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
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
        let val: Value = resp.body_mut().read_json().ok()?;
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

    fn via_ollama(
        &self,
        text: &str,
        sl: &str,
        tl: &str,
        gaming_chat: bool,
        context: &str,
    ) -> Option<String> {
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
        let ctx_block = if context.trim().is_empty() {
            String::new()
        } else {
            format!("Previous dialogue context (for pronouns/tone only, do NOT translate context): {context}\n")
        };
        let hints = self.glossary_hints(text);
        let hint_block = if hints.is_empty() {
            String::new()
        } else {
            format!("Always use these fixed translations: {hints}.\n")
        };
        let prompt = if tl == "en" {
            if gaming_chat {
                format!("Translate this {sl_name} GTA Online player chat message into short, natural casual English gaming chat. Output ONLY the English message, no quotes, no explanation:\n{text}")
            } else {
                format!("Translate from {sl_name} to English. Output ONLY the translation, no quotes, no explanation:\n{text}")
            }
        } else {
            format!("{ctx_block}{hint_block}Translate this game text from English to short, natural {tl_name}. Keep proper names (Los Santos, Davis, Kosatka, Cayo Perico, Lester, Pavel, Oppressor) intact. Output ONLY the {tl_name} translation, no quotes, no explanation:\n{text}")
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

        let agent = http_agent(Duration::from_secs(12));
        let mut resp = match agent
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

        let val: Value = resp.body_mut().read_json().ok()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glossary_hints_matches_whole_words_case_insensitively() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_gl_hints_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let tr = Translator::new(&dir, "qwen3:8b");
        let _ = tr.add_glossary_entry("Nightclub", "Gece Kulübü");
        let _ = tr.add_glossary_entry("Bunker", "Sığınak");
        let hints = tr.glossary_hints("Deliver supplies from the nightclub to your BUNKER.");
        assert!(hints.contains("Nightclub → Gece Kulübü"), "hints={hints}");
        assert!(hints.contains("Bunker → Sığınak"), "hints={hints}");
        let none = tr.glossary_hints("Head to the beach now.");
        assert!(none.is_empty(), "none={none}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deepl_endpoint_selects_free_vs_pro() {
        assert_eq!(
            deepl_endpoint_for_key("1234-abcd:fx"),
            "https://api-free.deepl.com/v2/translate"
        );
        assert_eq!(
            deepl_endpoint_for_key("1234-abcd-pro"),
            "https://api.deepl.com/v2/translate"
        );
    }

    #[test]
    fn libretranslate_url_normalization() {
        assert_eq!(
            normalize_libretranslate_url("http://127.0.0.1:5000").as_deref(),
            Some("http://127.0.0.1:5000/translate")
        );
        assert_eq!(
            normalize_libretranslate_url("https://lt.example.com/translate/").as_deref(),
            Some("https://lt.example.com/translate")
        );
        assert!(normalize_libretranslate_url("").is_none());
        assert!(normalize_libretranslate_url("file:///etc/passwd").is_none());
    }

    #[test]
    fn ollama_only_privacy_mode_never_uses_cloud() {
        let dir = std::env::temp_dir().join(format!("gta5_tr_priv_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let tr = Translator::new(&dir, "qwen3:8b");
        // Mark Ollama as offline so any cloud fallback would have been caught
        *tr.ollama_offline_until.lock().unwrap() = Some(Instant::now() + Duration::from_secs(60));

        // Curated offline idioms still work instantaneously
        let idiom = tr.translate_en_to_target_ex(&TranslateRequest {
            text: "Lose the Cops.",
            source_lang: "en",
            target_lang: "tr",
            zone_key: "Subtitle",
            mode: EngineMode::OllamaOnly,
            mask_player_names: true,
            deepl_api_key: "fake:fx",
            libretranslate_url: "http://127.0.0.1:5000",
            llm_api_url: "https://api.groq.com/openai",
            llm_api_key: "sk-fake",
            llm_model: "llama-3.3-70b-versatile",
            llm_system_prompt: "",
        });
        assert_eq!(idiom.as_deref(), Some("Polislerden kurtul."));

        // Non-cached novel text must return None (zero external cloud request attempted)
        let novel = tr.translate_en_to_target_ex(&TranslateRequest {
            text: "This novel sentence is definitely not in the offline cache.",
            source_lang: "en",
            target_lang: "tr",
            zone_key: "Subtitle",
            mode: EngineMode::OllamaOnly,
            mask_player_names: true,
            deepl_api_key: "fake:fx",
            libretranslate_url: "http://127.0.0.1:5000",
            llm_api_url: "https://api.groq.com/openai",
            llm_api_key: "sk-fake",
            llm_model: "llama-3.3-70b-versatile",
            llm_system_prompt: "",
        });
        assert!(novel.is_none());
        let snap = tr.metrics_snapshot();
        assert_eq!(snap.total_requests, 2);
        assert_eq!(snap.idiom_hits, 1);
        assert_eq!(snap.network_failures, 1);
        assert_eq!(snap.cache_hit_pct, 50);

        // Glossary add/list/remove roundtrip
        let n = tr
            .add_glossary_entry("Kosatka", "Kosatka Denizaltısı")
            .unwrap();
        assert!(n >= 1);
        assert!(tr
            .list_glossary_entries()
            .iter()
            .any(|(k, v)| k == "Kosatka" && v == "Kosatka Denizaltısı"));
        assert!(tr.remove_glossary_entry("kosatka").unwrap());
        assert!(!tr
            .list_glossary_entries()
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("kosatka")));

        // Context buffer caps at 3 lines
        tr.record_context("Line one.");
        tr.record_context("Line two.");
        tr.record_context("Line three.");
        tr.record_context("Line four.");
        let ctx = tr.context_snapshot();
        assert!(!ctx.contains("Line one."));
        assert!(ctx.contains("Line two.") && ctx.contains("Line four."));

        // Pin cache override returns pinned translation immediately even in OllamaOnly offline mode
        tr.pin_cache_override("Take him out now!", "tr", "Onu hemen indir!")
            .unwrap();
        let pinned = tr.translate_en_to_target_ex(&TranslateRequest {
            text: "Take him out now!",
            source_lang: "en",
            target_lang: "tr",
            zone_key: "Subtitle",
            mode: EngineMode::OllamaOnly,
            mask_player_names: true,
            deepl_api_key: "",
            libretranslate_url: "",
            llm_api_url: "",
            llm_api_key: "",
            llm_model: "",
            llm_system_prompt: "",
        });
        assert_eq!(pinned.as_deref(), Some("Onu hemen indir!"));

        // Community glossary export + merge roundtrip
        let exp = dir.join("pack.json");
        tr.export_glossary_to(&exp).unwrap();
        fs::write(
            &exp,
            r#"{"Kosatka": "Korsan Denizaltı", "Nightshark": "Nightshark Zırhlı"}"#,
        )
        .unwrap();
        let (added, total) = tr.import_merge_glossary_from(&exp).unwrap();
        assert_eq!(added, 2);
        assert!(total >= 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn openai_compat_url_normalization_works() {
        assert_eq!(
            normalize_openai_compat_url("https://api.groq.com/openai").as_deref(),
            Some("https://api.groq.com/openai/v1/chat/completions")
        );
        assert_eq!(
            normalize_openai_compat_url("https://generativelanguage.googleapis.com/v1beta/openai")
                .as_deref(),
            Some("https://generativelanguage.googleapis.com/v1beta/openai/chat/completions")
        );
        assert_eq!(
            normalize_openai_compat_url("http://127.0.0.1:1234/v1").as_deref(),
            Some("http://127.0.0.1:1234/v1/chat/completions")
        );
        assert_eq!(
            normalize_openai_compat_url("https://openrouter.ai/api").as_deref(),
            Some("https://openrouter.ai/api/v1/chat/completions")
        );
        assert_eq!(
            normalize_openai_compat_url("https://api.openai.com/v1/chat/completions").as_deref(),
            Some("https://api.openai.com/v1/chat/completions")
        );
        assert!(normalize_openai_compat_url("ftp://bad").is_none());
    }
}
