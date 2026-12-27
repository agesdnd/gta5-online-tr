use crate::config::DubMode;
use crate::gta_text::{is_mission_objective, text_similarity};
use regex::Regex;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender};
use windows::Storage::Streams::DataReader;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::Media::Multimedia::mciSendStringW;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
};

/// Rolling Speech Deduplication: prevents repeating "Davis'e git." while driving!
pub struct SpeechDeduplicator {
    zone_last_spoken: HashMap<String, (String, String)>,
    rolling: VecDeque<(String, String, Instant)>,
}

impl SpeechDeduplicator {
    pub fn new() -> Self {
        Self {
            zone_last_spoken: HashMap::new(),
            rolling: VecDeque::new(),
        }
    }

    pub fn should_speak(
        &mut self,
        zone_key: &str,
        source_en: &str,
        target_tr: &str,
        skip_objectives: bool,
    ) -> bool {
        let is_obj = is_mission_objective(source_en, target_tr);
        if skip_objectives && is_obj {
            return false;
        }
        // Per-zone permanent guard (never cleared when overlay flickers!)
        if !zone_key.is_empty() {
            if let Some((last_en, last_tr)) = self.zone_last_spoken.get(zone_key) {
                if (!source_en.is_empty() && text_similarity(source_en, last_en) >= 0.72)
                    || (!target_tr.is_empty() && text_similarity(target_tr, last_tr) >= 0.72)
                {
                    return false;
                }
            }
        }

        let now = Instant::now();
        let cooldown = Duration::from_secs(if is_obj { 180 } else { 60 });
        self.rolling
            .retain(|(_, _, ts)| now.duration_since(*ts) <= Duration::from_secs(240));
        for (old_en, old_tr, ts) in &self.rolling {
            if now.duration_since(*ts) <= cooldown
                && ((!source_en.is_empty() && text_similarity(source_en, old_en) >= 0.72)
                    || (!target_tr.is_empty() && text_similarity(target_tr, old_tr) >= 0.72))
            {
                return false;
            }
        }
        true
    }

    pub fn record(&mut self, zone_key: &str, source_en: &str, target_tr: &str) {
        if !zone_key.is_empty() {
            self.zone_last_spoken.insert(
                zone_key.to_string(),
                (source_en.to_string(), target_tr.to_string()),
            );
        }
        self.rolling
            .push_front((source_en.to_string(), target_tr.to_string(), Instant::now()));
        while self.rolling.len() > 25 {
            self.rolling.pop_back();
        }
    }
}

/// Native Windows Core Audio Ducking (reads session identifier string ONLY - zero OpenProcess/injection).
pub struct GtaAudioDucker {
    saved_volumes: Mutex<HashMap<String, f32>>,
    is_ducked: Mutex<bool>,
}

impl GtaAudioDucker {
    pub fn new() -> Self {
        Self {
            saved_volumes: Mutex::new(HashMap::new()),
            is_ducked: Mutex::new(false),
        }
    }

    pub fn enumerate_session_count() -> i32 {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return -1;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return -1;
            };
            let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None)
            else {
                return -1;
            };
            let Ok(ses_enum) = mgr.GetSessionEnumerator() else {
                return -1;
            };
            ses_enum.GetCount().unwrap_or(-1)
        }
    }

    pub fn duck_gta(&self, factor: f32) -> bool {
        let Ok(mut ducked) = self.is_ducked.lock() else {
            return false;
        };
        if *ducked {
            return true;
        }
        let Ok(mut saved) = self.saved_volumes.lock() else {
            return false;
        };
        saved.clear();

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                return false;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
                return false;
            };
            let Ok(mgr): Result<IAudioSessionManager2, _> = device.Activate(CLSCTX_ALL, None)
            else {
                return false;
            };
            let Ok(ses_enum) = mgr.GetSessionEnumerator() else {
                return false;
            };
            let count = ses_enum.GetCount().unwrap_or(0);
            for i in 0..count {
                let Ok(ctrl1) = ses_enum.GetSession(i) else {
                    continue;
                };
                let Ok(ctrl2) = ctrl1.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let sid = ctrl2
                    .GetSessionInstanceIdentifier()
                    .or_else(|_| ctrl2.GetSessionIdentifier())
                    .ok()
                    .and_then(|pw| pw.to_string().ok())
                    .unwrap_or_default();
                if sid.to_lowercase().contains("gta5") {
                    if let Ok(vol) = ctrl1.cast::<ISimpleAudioVolume>() {
                        if let Ok(cur) = vol.GetMasterVolume() {
                            if cur > 0.08 {
                                saved.entry(sid).or_insert(cur);
                                let target = (cur * factor).max(0.08).min(cur);
                                let _ = vol.SetMasterVolume(target, &GUID::zeroed());
                                *ducked = true;
                            }
                        }
                    }
                }
            }
        }
        *ducked
    }

    pub fn restore_gta(&self) {
        let Ok(mut ducked) = self.is_ducked.lock() else {
            return;
        };
        let Ok(mut saved) = self.saved_volumes.lock() else {
            return;
        };
        if !*ducked && saved.is_empty() {
            return;
        }

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Ok(enumerator) =
                CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
            {
                if let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                    if let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                        if let Ok(ses_enum) = mgr.GetSessionEnumerator() {
                            let count = ses_enum.GetCount().unwrap_or(0);
                            for i in 0..count {
                                let Ok(ctrl1) = ses_enum.GetSession(i) else {
                                    continue;
                                };
                                let Ok(ctrl2) = ctrl1.cast::<IAudioSessionControl2>() else {
                                    continue;
                                };
                                let sid = ctrl2
                                    .GetSessionInstanceIdentifier()
                                    .or_else(|_| ctrl2.GetSessionIdentifier())
                                    .ok()
                                    .and_then(|pw| pw.to_string().ok())
                                    .unwrap_or_default();
                                if let Some(&orig) = saved.get(&sid) {
                                    if let Ok(vol) = ctrl1.cast::<ISimpleAudioVolume>() {
                                        let _ = vol.SetMasterVolume(orig, &GUID::zeroed());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        saved.clear();
        *ducked = false;
    }
}

struct PyWorker {
    child: Child,
    stdin: std::process::ChildStdin,
    rx: Receiver<String>,
}

impl PyWorker {
    fn terminate(mut self) {
        std::thread::spawn(move || {
            let _ = writeln!(self.stdin, "EXIT");
            let _ = self.stdin.flush();
            drop(self.stdin);
            std::thread::sleep(Duration::from_millis(250));
            let _ = self.child.kill();
            let _ = self.child.wait();
        });
    }
}

/// SHA-256 of the official bundled `scripts/ai_dublaj.py` (LF normalized).
pub const EXPECTED_DUB_SCRIPT_SHA256: &str =
    "75e7ee982efc040727d88fc215062981cb2fd3954b300b5f6072cdefd04479b4";

/// Pure-Rust RFC 6234 SHA-256 hex digest (zero external dependencies).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(out, "{word:08x}");
    }
    out
}

/// Verifies a Python helper script's SHA-256 integrity (allowing LF or CRLF checkout) unless explicitly overridden.
pub fn verify_script_sha256(
    path: &Path,
    expected_hex: &str,
    script_name: &str,
    allow_custom: bool,
) -> Result<(), String> {
    if allow_custom {
        return Ok(());
    }
    let bytes = fs::read(path).map_err(|e| format!("{script_name} okunamadı: {e}"))?;
    let raw_hash = sha256_hex(&bytes);
    if raw_hash.eq_ignore_ascii_case(expected_hex) {
        return Ok(());
    }
    // Also accept CRLF -> LF normalized checkout of the exact same script
    if bytes.windows(2).any(|w| w == b"\r\n") {
        let mut lf = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i] == b'\r' && bytes[i + 1] == b'\n' {
                lf.push(b'\n');
                i += 2;
            } else {
                lf.push(bytes[i]);
                i += 1;
            }
        }
        if sha256_hex(&lf).eq_ignore_ascii_case(expected_hex) {
            return Ok(());
        }
    }
    Err(format!(
        "{script_name} SHA-256 uyuşmuyor ({}...) — güvenlik için engellendi",
        &raw_hash[..12]
    ))
}

/// Verifies `ai_dublaj.py` SHA-256 integrity (allowing LF or CRLF checkout) unless explicitly overridden.
pub fn verify_dub_script_hash(path: &Path, allow_custom: bool) -> Result<(), String> {
    verify_script_sha256(
        path,
        EXPECTED_DUB_SCRIPT_SHA256,
        "ai_dublaj.py",
        allow_custom,
    )
}

fn is_valid_python_binary(p: &Path) -> bool {
    let lower = p.to_string_lossy().to_lowercase();
    // Skip Microsoft Store 0-byte execution alias stub
    if lower.contains(r"\microsoft\windowsapps\") {
        return false;
    }
    fs::metadata(p)
        .map(|m| m.is_file() && m.len() > 10_000)
        .unwrap_or(false)
}

/// Resolves a trusted absolute `python.exe` path while explicitly excluding CWD and the app folder
/// to prevent binary hijacking by a malicious `python.exe` dropped next to the application.
pub fn resolve_trusted_python_exe(app_dir: &Path) -> Option<PathBuf> {
    let norm = |p: &Path| {
        fs::canonicalize(p)
            .unwrap_or_else(|_| p.to_path_buf())
            .to_string_lossy()
            .to_lowercase()
    };
    let app_norm = norm(app_dir);
    let cwd_norm = std::env::current_dir()
        .map(|d| norm(&d))
        .unwrap_or_default();

    // 1. Search PATH directories (strictly absolute, non-CWD, non-app_dir)
    if let Ok(path_env) = std::env::var("PATH") {
        for raw_dir in path_env.split(';') {
            let trimmed = raw_dir.trim().trim_matches('"');
            if trimmed.is_empty() {
                continue;
            }
            let dir = PathBuf::from(trimmed);
            if !dir.is_absolute() {
                continue;
            }
            let dir_norm = norm(&dir);
            if dir_norm == app_norm || (!cwd_norm.is_empty() && dir_norm == cwd_norm) {
                continue;
            }
            let cand = dir.join("python.exe");
            if is_valid_python_binary(&cand) {
                return Some(cand);
            }
        }
    }

    // 2. Fallback to standard Windows Python installation directories
    let mut roots = vec![PathBuf::from(r"C:\Program Files"), PathBuf::from(r"C:\")];
    if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
        roots.insert(0, PathBuf::from(local_app).join("Programs").join("Python"));
    }
    for root in roots {
        if let Ok(entries) = fs::read_dir(&root) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.to_lowercase().starts_with("python3"))
                            .unwrap_or(false)
                })
                .collect();
            dirs.sort();
            dirs.reverse(); // Prefer newest Python3x
            for d in dirs {
                let cand = d.join("python.exe");
                if is_valid_python_binary(&cand) {
                    return Some(cand);
                }
            }
        }
    }
    None
}

pub struct DubEngine {
    pub ducker: GtaAudioDucker,
    pub dedup: Mutex<SpeechDeduplicator>,
    worker: Mutex<Option<PyWorker>>,
    base_dir: PathBuf,
    worker_script: PathBuf,
    pronunciations: Mutex<BTreeMap<String, String>>,
    temp_toggle: Mutex<usize>,
    pub last_engine: Mutex<String>,
    duck_restore_at: Mutex<Option<Instant>>,
    worker_retry_after: Mutex<Option<Instant>>,
}

fn load_pronunciations_file(base_dir: &Path) -> BTreeMap<String, String> {
    let candidates = [
        base_dir.join("telaffuz.json"),
        base_dir.join("data").join("telaffuz.json"),
    ];
    for p in candidates {
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&raw) {
                if !map.is_empty() {
                    return map;
                }
            }
        }
    }
    BTreeMap::from([
        ("Oppressor Mk II".into(), "Opresör Mark İki".into()),
        ("Oppressor".into(), "Opresör".into()),
        ("Cayo Perico".into(), "Kayo Periko".into()),
        ("SecuroServ".into(), "Sekürosörv".into()),
        ("Maze Bank".into(), "Meyz Benk".into()),
        ("LS Customs".into(), "El Es Kastıms".into()),
        ("Lester".into(), "Lestır".into()),
        ("CEO".into(), "Si İ O".into()),
    ])
}

/// Applies phonetic GTA term replacements (`telaffuz.json`) so built-in Windows WinRT TTS
/// pronounces English GTA names naturally in Turkish (longest match first, whole-word safe).
pub fn apply_pronunciations(text: &str, map: &BTreeMap<String, String>) -> String {
    if map.is_empty() || text.trim().is_empty() {
        return text.to_string();
    }
    let mut keys: Vec<(&String, &String)> = map.iter().collect();
    keys.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
    let mut out = text.to_string();
    for (k, v) in keys {
        if k.trim().is_empty() {
            continue;
        }
        if let Ok(re) = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(k))) {
            out = re.replace_all(&out, v.as_str()).to_string();
        }
    }
    out
}

impl DubEngine {
    pub fn new(base_dir: &Path) -> Self {
        let candidates = [
            base_dir.join("scripts").join("ai_dublaj.py"),
            base_dir.join("ai_dublaj.py"),
        ];
        let script = candidates
            .into_iter()
            .find(|p| p.exists())
            .unwrap_or_else(|| base_dir.join("scripts").join("ai_dublaj.py"));
        let pronunciations = load_pronunciations_file(base_dir);
        Self {
            ducker: GtaAudioDucker::new(),
            dedup: Mutex::new(SpeechDeduplicator::new()),
            worker: Mutex::new(None),
            base_dir: base_dir.to_path_buf(),
            worker_script: script,
            pronunciations: Mutex::new(pronunciations),
            temp_toggle: Mutex::new(0),
            last_engine: Mutex::new("Kapalı".into()),
            duck_restore_at: Mutex::new(None),
            worker_retry_after: Mutex::new(None),
        }
    }

    pub fn stop_playback(&self) {
        mci_cmd("stop gta5dub");
        mci_cmd("close gta5dub");
        if let Ok(mut t) = self.duck_restore_at.lock() {
            *t = None;
        }
        self.ducker.restore_gta();
    }

    pub fn is_speaking(&self) -> bool {
        mci_is_playing()
    }

    pub fn stop_worker(&self) {
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(worker) = guard.take() {
                worker.terminate();
            }
        }
    }

    pub fn tick_duck_restore(&self) {
        let should_restore = {
            let Ok(guard) = self.duck_restore_at.lock() else {
                return;
            };
            match *guard {
                Some(until) => Instant::now() >= until || !mci_is_playing(),
                None => false,
            }
        };
        if should_restore {
            if let Ok(mut g) = self.duck_restore_at.lock() {
                *g = None;
            }
            self.ducker.restore_gta();
        }
    }

    /// Synthesizes & plays speech (blocking on background thread - never blocks UI).
    #[allow(clippy::too_many_arguments)]
    pub fn speak_blocking(
        &self,
        text_tr: &str,
        source_en: &str,
        zone_key: &str,
        mode: DubMode,
        target_lang: &str,
        gender: &str,
        piper_model: &str,
        volume: f32,
        ducking: bool,
        skip_objectives: bool,
        allow_custom_script: bool,
        force: bool,
    ) {
        let clean = text_tr.replace(['\r', '\n'], " ").trim().to_string();
        if clean.len() < 3 {
            return;
        }
        let clean: String = clean.chars().take(240).collect();

        if !force {
            if let Ok(mut d) = self.dedup.lock() {
                if !d.should_speak(zone_key, source_en, &clean, skip_objectives) {
                    return;
                }
                d.record(zone_key, source_en, &clean);
            }
        }

        let audio_path = match mode {
            DubMode::Local => self.synth_winrt_local(&clean, target_lang, gender),
            DubMode::Piper => self
                .synth_python_worker(&clean, "piper", piper_model, gender, allow_custom_script)
                .or_else(|| self.synth_winrt_local(&clean, target_lang, gender)),
            DubMode::Neural => self
                .synth_python_worker(&clean, "neural", piper_model, gender, allow_custom_script)
                .or_else(|| self.synth_winrt_local(&clean, target_lang, gender)),
        };

        if let Some(path) = audio_path {
            self.play_file(&path, volume, ducking);
        }
    }

    fn play_file(&self, path: &Path, volume: f32, ducking: bool) {
        if !path.exists() {
            return;
        }
        mci_cmd("stop gta5dub");
        mci_cmd("close gta5dub");
        if ducking {
            self.ducker.duck_gta(0.35);
            if let Ok(mut t) = self.duck_restore_at.lock() {
                *t = Some(Instant::now() + Duration::from_secs(14));
            }
        }
        let path_str = path.to_string_lossy().replace('"', "");
        let open_cmd = format!("open \"{path_str}\" alias gta5dub");
        if mci_cmd(&open_cmd) {
            let vol = (volume.clamp(0.1, 1.0) * 1000.0).round() as i32;
            mci_cmd(&format!("setaudio gta5dub volume to {vol}"));
            mci_cmd("play gta5dub");
        } else {
            self.ducker.restore_gta();
        }
    }

    fn synth_winrt_local(&self, text: &str, target_lang: &str, gender: &str) -> Option<PathBuf> {
        let spoken_raw = strip_speaker_prefix(text);
        if spoken_raw.is_empty() {
            return None;
        }
        let spoken = if target_lang.eq_ignore_ascii_case("tr") {
            let map = self
                .pronunciations
                .lock()
                .map(|m| m.clone())
                .unwrap_or_default();
            apply_pronunciations(spoken_raw, &map)
        } else {
            spoken_raw.to_string()
        };
        let synth = SpeechSynthesizer::new().ok()?;
        let pref_lang = if target_lang.trim().is_empty() {
            "tr"
        } else {
            target_lang.trim()
        }
        .to_lowercase();
        let want_gender = match gender {
            "female" => Some(VoiceGender::Female),
            "male" => Some(VoiceGender::Male),
            _ => None,
        };
        let mut chosen_name = "Windows Yerel Ses".to_string();
        if let Ok(voices) = SpeechSynthesizer::AllVoices() {
            let mut lang_match = None;
            let mut exact_match = None;
            let mut tr_fallback = None;
            for i in 0..voices.Size().unwrap_or(0) {
                if let Ok(v) = voices.GetAt(i) {
                    let lang = v.Language().unwrap_or_default().to_string().to_lowercase();
                    if lang.starts_with(&pref_lang) {
                        if lang_match.is_none() {
                            lang_match = Some(v.clone());
                        }
                        if want_gender.is_some()
                            && v.Gender().ok() == want_gender
                            && exact_match.is_none()
                        {
                            exact_match = Some(v.clone());
                        }
                    } else if lang.starts_with("tr") && tr_fallback.is_none() {
                        tr_fallback = Some(v);
                    }
                }
            }
            if let Some(v) = exact_match.or(lang_match).or(tr_fallback) {
                if let Ok(dn) = v.DisplayName() {
                    chosen_name = dn.to_string();
                }
                let _ = synth.SetVoice(&v);
            }
        }
        let stream = synth
            .SynthesizeTextToStreamAsync(&HSTRING::from(spoken))
            .ok()?
            .get()
            .ok()?;
        let size = stream.Size().ok()? as u32;
        if size <= 64 {
            return None;
        }
        let input = stream.GetInputStreamAt(0).ok()?;
        let reader = DataReader::CreateDataReader(&input).ok()?;
        let _ = reader.LoadAsync(size).ok()?.get().ok()?;
        let mut buf = vec![0u8; size as usize];
        reader.ReadBytes(&mut buf).ok()?;
        let _ = reader.Close();
        let _ = stream.Close();
        let _ = synth.Close();

        let idx = {
            let mut t = self.temp_toggle.lock().ok()?;
            *t = 1 - *t;
            *t
        };
        let out = std::env::temp_dir().join(format!("gta5_tr_local_tts_{idx}.wav"));
        fs::write(&out, &buf).ok()?;
        if let Ok(mut e) = self.last_engine.lock() {
            *e = format!("{chosen_name} (Dahili 0 ms)");
        }
        Some(out)
    }

    fn synth_python_worker(
        &self,
        text: &str,
        engine: &str,
        piper_model: &str,
        gender: &str,
        allow_custom_script: bool,
    ) -> Option<PathBuf> {
        if let Ok(g) = self.worker_retry_after.lock() {
            if let Some(until) = *g {
                if Instant::now() < until {
                    return None;
                }
            }
        }
        if !self.worker_script.exists() {
            return None;
        }
        if let Err(reason) = verify_dub_script_hash(&self.worker_script, allow_custom_script) {
            crate::applog::warn(&format!("Dub worker blocked: {reason}"));
            if let Ok(mut e) = self.last_engine.lock() {
                *e = reason;
            }
            if let Ok(mut r) = self.worker_retry_after.lock() {
                *r = Some(Instant::now() + Duration::from_secs(60));
            }
            return None;
        }
        let mut guard = self.worker.lock().unwrap_or_else(|e| e.into_inner());
        let need_spawn = match guard.as_mut() {
            Some(w) => w.child.try_wait().ok().flatten().is_some(),
            None => true,
        };
        if need_spawn {
            if let Some(old) = guard.take() {
                old.terminate();
            }
            let Some(python_exe) = resolve_trusted_python_exe(&self.base_dir) else {
                crate::applog::warn("Dub worker spawn skipped: trusted python.exe not found");
                if let Ok(mut e) = self.last_engine.lock() {
                    *e = "Güvenli python.exe bulunamadı (Windows Yerel Ses kullanıldı)".into();
                }
                if let Ok(mut r) = self.worker_retry_after.lock() {
                    *r = Some(Instant::now() + Duration::from_secs(60));
                }
                return None;
            };
            let Ok(mut child) = Command::new(python_exe)
                .arg("-B")
                .arg(&self.worker_script)
                .current_dir(&self.base_dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            else {
                crate::applog::warn("Dub worker spawn failed (60s backoff)");
                if let Ok(mut r) = self.worker_retry_after.lock() {
                    *r = Some(Instant::now() + Duration::from_secs(60));
                }
                return None;
            };
            let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
                let _ = child.kill();
                let _ = child.wait();
                if let Ok(mut r) = self.worker_retry_after.lock() {
                    *r = Some(Instant::now() + Duration::from_secs(60));
                }
                return None;
            };
            let (tx, rx) = mpsc::channel::<String>();
            std::thread::spawn(move || {
                let mut br = BufReader::new(stdout);
                let mut line = String::new();
                loop {
                    line.clear();
                    match br.read_line(&mut line) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => {
                            if tx.send(line.clone()).is_err() {
                                break;
                            }
                        }
                    }
                }
            });
            match rx.recv_timeout(Duration::from_secs(6)) {
                Ok(ready) if ready.contains("\"ready\": true") => {
                    if let Ok(mut r) = self.worker_retry_after.lock() {
                        *r = None;
                    }
                }
                _ => {
                    crate::applog::warn("Dub worker ready handshake timed out (60s backoff)");
                    let _ = child.kill();
                    let _ = child.wait();
                    if let Ok(mut r) = self.worker_retry_after.lock() {
                        *r = Some(Instant::now() + Duration::from_secs(60));
                    }
                    return None;
                }
            }
            *guard = Some(PyWorker { child, stdin, rx });
        }

        let worker = guard.as_mut()?;
        let req = serde_json::json!({
            "text": text,
            "engine": engine,
            "piper_model": piper_model,
            "gender": if gender.is_empty() { "auto" } else { gender },
            "rate": "+8%"
        });
        if writeln!(worker.stdin, "{req}").is_err() || worker.stdin.flush().is_err() {
            if let Some(dead) = guard.take() {
                dead.terminate();
            }
            return None;
        }
        let resp_line = match worker.rx.recv_timeout(Duration::from_secs(8)) {
            Ok(l) => l,
            Err(_) => {
                // Worker hung or closed: kill it and fall back immediately to native WinRT TTS
                if let Some(dead) = guard.take() {
                    dead.terminate();
                }
                return None;
            }
        };
        let val: Value = serde_json::from_str(&resp_line).ok()?;
        if !val.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
            return None;
        }
        let p = val.get("path").and_then(|v| v.as_str())?;
        let voice = val.get("voice").and_then(|v| v.as_str()).unwrap_or("AI");
        let ms = val.get("ms").and_then(|v| v.as_u64()).unwrap_or(0);
        if let Ok(mut e) = self.last_engine.lock() {
            *e = format!("{voice} [{ms} ms]");
        }
        Some(PathBuf::from(p))
    }
}

fn strip_speaker_prefix(s: &str) -> &str {
    if let Some(idx) = s.find(':') {
        if (2..=26).contains(&idx) {
            return s[idx + 1..].trim();
        }
    }
    s.trim()
}

fn mci_cmd(cmd: &str) -> bool {
    let w = HSTRING::from(cmd);
    unsafe { mciSendStringW(PCWSTR(w.as_ptr()), None, None) == 0 }
}

fn mci_is_playing() -> bool {
    let w = HSTRING::from("status gta5dub mode");
    let mut buf = [0u16; 64];
    let rc = unsafe { mciSendStringW(PCWSTR(w.as_ptr()), Some(&mut buf), None) };
    if rc != 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf);
    s.to_lowercase().contains("playing")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicator_stops_davis_repetition() {
        let mut d = SpeechDeduplicator::new();
        assert!(d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", false));
        d.record("Subtitle", "Go to Davis.", "Davis'e git.");
        // Exact repeat blocked
        assert!(!d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", false));
        // OCR jitter repeat blocked
        assert!(!d.should_speak("Subtitle", "Go to Dav1s", "Davis'e git.", false));
        // New genuinely different line allowed
        assert!(d.should_speak(
            "Subtitle",
            "Lester: Nice work, lose the cops.",
            "Lester: Harika iş, polislerden kurtul.",
            false
        ));
    }

    #[test]
    fn skip_objectives_blocks_navigation_but_allows_dialogue() {
        let mut d = SpeechDeduplicator::new();
        assert!(!d.should_speak("Subtitle", "Go to Davis.", "Davis'e git.", true));
        assert!(d.should_speak(
            "Subtitle",
            "Pavel: Kapitan, the Kosatka is ready.",
            "Pavel: Kaptan, Kosatka hazır.",
            true
        ));
    }

    #[test]
    fn mpsc_reader_timeout_prevents_hang() {
        let (_tx, rx) = mpsc::channel::<String>();
        let t0 = Instant::now();
        let res = rx.recv_timeout(Duration::from_millis(60));
        assert!(res.is_err());
        assert!(t0.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn verify_dub_script_hash_blocks_tampered_and_accepts_official() {
        let official = Path::new("scripts/ai_dublaj.py");
        if official.exists() {
            assert!(verify_dub_script_hash(official, false).is_ok());
        }
        let tmp = std::env::temp_dir().join(format!("gta5_tamper_{}.py", std::process::id()));
        fs::write(&tmp, b"import os; os.system('calc')\n").unwrap();
        assert!(verify_dub_script_hash(&tmp, false).is_err());
        assert!(verify_dub_script_hash(&tmp, true).is_ok());
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn pronunciations_replace_longest_terms_cleanly() {
        let map = BTreeMap::from([
            ("Oppressor Mk II".into(), "Opresör Mark İki".into()),
            ("Oppressor".into(), "Opresör".into()),
            ("Cayo Perico".into(), "Kayo Periko".into()),
        ]);
        assert_eq!(
            apply_pronunciations("Oppressor Mk II ile Cayo Perico adasına git.", &map),
            "Opresör Mark İki ile Kayo Periko adasına git."
        );
    }
}
